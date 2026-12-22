//! `eventindex-mcp --events`: the MCP server lists the events in the file.

use std::path::{Path, PathBuf};
use std::process::Command;

use api_gateway::{EventCalendar, PortfolioService};
use compliance_router::PolicyGraph;
use eventindex_mcp::EventIndexMcp;
use rmcp::{model::CallToolRequestParams, ServiceExt};

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

#[tokio::test]
async fn list_surfaces_returns_exactly_the_events_in_the_file() {
    let calendar = EventCalendar::load(&example("events.json")).unwrap();
    let server =
        EventIndexMcp::with_portfolio(PolicyGraph::new(), PortfolioService::with_events(calendar));
    let (server_io, client_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move {
        let _ = server.serve(server_io).await.unwrap().waiting().await;
    });
    let client = ().serve(client_io).await.unwrap();
    let result = client
        .call_tool(CallToolRequestParams::new("list_surfaces"))
        .await
        .unwrap();
    let surfaces = result.structured_content.unwrap()["surfaces"].clone();
    let listed: Vec<_> = surfaces
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["surface_id"].as_str().unwrap(),
                s["expected_resolution"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("US-CPI-DEC-2026", "2027-01-13T13:30:00Z"),
            ("FOMC-JAN-2027", "2027-01-27T19:00:00Z"),
            ("PDUFA-DRUG-ABC", "2027-03-15T21:00:00Z"),
        ]
    );
    client.cancel().await.unwrap();
}

fn self_check(events: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_eventindex-mcp"))
        .args(["--self-check", "--events"])
        .arg(events)
        .env_remove("EVENTINDEX_CONFIG")
        .env_remove("RUST_LOG")
        .output()
        .unwrap()
}

#[test]
fn the_binary_reports_the_sha256_on_stderr() {
    let path = example("events.json");
    let out = self_check(&path);
    assert!(out.status.success(), "{out:?}");
    let stderr = String::from_utf8(out.stderr).unwrap();
    let sha256 = EventCalendar::load(&path).unwrap().sha256().to_string();
    assert!(stderr.contains(&sha256), "{stderr}");
    assert!(stderr.contains("3 events"), "{stderr}");
    assert!(!String::from_utf8(out.stdout).unwrap().contains(&sha256));
}

#[test]
fn an_invalid_file_stops_the_binary() {
    let out = self_check(&example("README.md"));
    assert!(!out.status.success());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("README.md"), "{stderr}");
}
