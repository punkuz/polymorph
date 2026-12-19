use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::sir::SirModule;

static RUN_ID: AtomicU64 = AtomicU64::new(0);

pub struct DiffResult {
    pub ts_output: String,
    pub go_output: String,
    pub matched: bool,
}

fn ts_harness(entry_name: &str, param_count: usize) -> String {
    format!(
        r#"
import {{ readFileSync }} from "node:fs";

const input = readFileSync(0, "utf8");
const calls: any[][] = JSON.parse(input);
const results: any[] = [];

for (const call of calls) {{
    if (call.length !== {param_count}) {{
        throw new Error(`expected {param_count} args, got ${{call.length}}`);
    }}
    results.push(({entry_name} as any)(...call));
}}

console.log(JSON.stringify(results));
"#
    )
}

pub fn run_diff(
    ts_source_path: &Path,
    module: &SirModule,
    go_source: &str,
    calls_json: &str,
) -> Result<DiffResult, String> {
    let entry = module.functions.first()
        .ok_or_else(|| "no functions in module".to_string())?;

    // Create an isolated temporary directory for this run.
    let run_id = RUN_ID.fetch_add(1, Ordering::Relaxed);
    let work_dir = std::env::temp_dir()
        .join(format!("polymorph-{}-{}", std::process::id(), run_id));

    fs::create_dir_all(&work_dir)
        .map_err(|e| format!("create temp directory: {e}"))?;

    let result = run_inner(
        ts_source_path,
        &work_dir,
        &entry.name,
        entry.params.len(),
        go_source,
        calls_json,
    );

    let _ = fs::remove_dir_all(&work_dir);
    result
}

fn run_inner(
    ts_source_path: &Path,
    work_dir: &Path,
    entry_name: &str,
    param_count: usize,
    go_source: &str,
    calls_json: &str,
) -> Result<DiffResult, String> {
    let original = fs::read_to_string(ts_source_path)
        .map_err(|e| format!("read TypeScript source: {e}"))?;

    let ts_path = work_dir.join("harness.ts");
    let go_path = work_dir.join("main.go");
    let input_path = work_dir.join("calls.json");

    let combined = format!(
        "{}\n{}",
        original,
        ts_harness(entry_name, param_count)
    );

    fs::write(&ts_path, combined)
        .map_err(|e| format!("write TypeScript harness: {e}"))?;

    fs::write(&go_path, go_source)
        .map_err(|e| format!("write generated Go: {e}"))?;

    fs::write(&input_path, calls_json)
        .map_err(|e| format!("write test inputs: {e}"))?;

    // Run original TypeScript through Node.
    let ts_input = File::open(&input_path)
        .map_err(|e| format!("open TS input: {e}"))?;

    let ts_output = Command::new("node")
        .arg(&ts_path)
        .stdin(Stdio::from(ts_input))
        .output()
        .map_err(|e| format!("run Node: {e}"))?;

    if !ts_output.status.success() {
        return Err(format!(
            "TypeScript execution failed:\n{}",
            String::from_utf8_lossy(&ts_output.stderr)
        ));
    }

    let ts_result =
        String::from_utf8_lossy(&ts_output.stdout).trim().to_string();

    // Compile generated Go directly. No go.mod or third-party modules needed.
    let binary_path = work_dir.join("polymorph-runner");

    let build = Command::new("go")
        .arg("build")
        .arg("-o")
        .arg(&binary_path)
        .arg(&go_path)
        .current_dir(work_dir)
        .output()
        .map_err(|e| format!("start Go compiler: {e}"))?;

    if !build.status.success() {
        return Err(format!(
            "Go compilation failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        ));
    }

    // Execute generated Go with exactly the same input.
    let go_input = File::open(&input_path)
        .map_err(|e| format!("open Go input: {e}"))?;

    let go_output = Command::new(&binary_path)
        .stdin(Stdio::from(go_input))
        .output()
        .map_err(|e| format!("run generated Go: {e}"))?;

    if !go_output.status.success() {
        return Err(format!(
            "Go execution failed:\n{}",
            String::from_utf8_lossy(&go_output.stderr)
        ));
    }

    let go_result =
        String::from_utf8_lossy(&go_output.stdout).trim().to_string();

    Ok(DiffResult {
        matched: ts_result == go_result,
        ts_output: ts_result,
        go_output: go_result,
    })
}
