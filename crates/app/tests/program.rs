//! The whole program, from keys to screen. Details belong in the tests of the
//! state and the view, which are much faster.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod support;

use serde_json::json;
use support::Zaseo;
use zaseo_paseo::testing::workspace;

const PREFIX: &str = "\x01";

#[tokio::test(flavor = "multi_thread")]
async fn a_message_reaches_the_daemon_and_its_reply_the_screen() {
    let mut zaseo = Zaseo::start().await;
    zaseo.see("demo-space").await;
    zaseo.see("demo-chat").await;
    let request = zaseo
        .daemon
        .next_request("fetch_agent_timeline_request")
        .await;
    let entry =
        json!({"item": {"type": "assistant_message", "text": "earlier reply"}, "seqEnd": 1});
    zaseo.daemon.respond(
        &request,
        "fetch_agent_timeline_response",
        json!({"agentId": "demo-chat", "direction": "tail", "epoch": "e", "entries": [entry]}),
    );
    zaseo.see("earlier reply").await;

    zaseo.type_text("안녕 agent\r");
    let sent = zaseo
        .daemon
        .next_request("send_agent_message_request")
        .await;
    assert_eq!(sent["text"], "안녕 agent");
    assert_eq!(sent["agentId"], "demo-chat");
    zaseo.daemon.send(
        "agent_stream",
        &json!({"agentId": "demo-chat", "epoch": "e", "seq": 3, "event": {
            "type": "timeline", "item": {"type": "assistant_message", "text": "live **reply**"},
        }}),
    );
    zaseo.see("live reply").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mouse_selects_text_of_the_chat() {
    let mut zaseo = Zaseo::start().await;
    let request = zaseo
        .daemon
        .next_request("fetch_agent_timeline_request")
        .await;
    let entry =
        json!({"item": {"type": "assistant_message", "text": "some quoted words"}, "seqEnd": 1});
    zaseo.daemon.respond(
        &request,
        "fetch_agent_timeline_response",
        json!({"agentId": "demo-chat", "direction": "tail", "epoch": "e", "entries": [entry]}),
    );
    zaseo.see("quoted").await;
    zaseo.drag_over("quoted");
    zaseo.see_marked("quoted").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dragged_border_is_where_it_was_left_in_the_next_run() {
    let mut zaseo = Zaseo::start().await;
    zaseo.see("demo-chat").await;
    // Terminals count from one: the border is between columns 32 and 33.
    zaseo.type_text("\x1b[<0;33;10M\x1b[<32;50;10M\x1b[<0;50;10m");
    zaseo.type_text(&format!("{PREFIX}q"));
    assert!(zaseo.wait_for_exit().await);
    let state = zaseo.home.path().join("state/zaseo/state.json");
    let state = std::fs::read_to_string(state).unwrap();
    let state: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["widths"]["workspaces"], 49);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_workspace_is_made_with_its_first_message() {
    let mut zaseo = Zaseo::start().await;
    zaseo.see("demo-chat").await;
    zaseo.type_text(&format!("{PREFIX}N"));
    zaseo.see("New workspace in").await;
    zaseo.type_text("\r");
    zaseo.see("On a new branch").await;
    zaseo.type_text("\rfix-it\r");
    zaseo.see("The first message creates").await;
    zaseo.type_text("hello\r");
    let request = zaseo.daemon.next_request("workspace.create.request").await;
    assert_eq!(request["source"]["branchName"], "fix-it");
    assert_eq!(request["firstAgentContext"]["prompt"], "hello");
    let directory = zaseo.home.path().join("fix-it");
    std::fs::create_dir(&directory).unwrap();
    let made = workspace("fix-space", directory.to_str().unwrap());
    zaseo.daemon.respond(
        &request,
        "workspace.create.response",
        json!({"workspace": made, "setupTerminalId": null, "error": null}),
    );
    let request = zaseo.daemon.next_request("create_agent_request").await;
    assert_eq!(request["workspaceId"], "fix-space");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_workspace_comes_back() {
    let mut zaseo = Zaseo::start().await;
    zaseo.see("demo-chat").await;
    let directory = zaseo.home.path().join("other");
    std::fs::create_dir(&directory).unwrap();
    let other = workspace("other-space", directory.to_str().unwrap());
    let update = json!({"kind": "upsert", "workspace": other});
    zaseo.daemon.send("workspace_update", &update);
    zaseo.see("other-space").await;

    zaseo.type_text(&format!("{PREFIX}X"));
    zaseo.see("Archive demo-space and its chats?").await;
    zaseo.type_text("y");
    let request = zaseo.daemon.next_request("archive_workspace_request").await;
    assert_eq!(request["workspaceId"], "demo-space");
    let removed = json!({"kind": "remove", "id": "demo-space"});
    zaseo.daemon.send("workspace_update", &removed);
    let done = json!({"workspaceId": "demo-space", "archivedAt": "now", "error": null});
    zaseo
        .daemon
        .respond(&request, "archive_workspace_response", done);
    zaseo.see("Archived demo-space").await;
    zaseo.see("Write a message to start a chat.").await;

    zaseo.type_text(&format!("{PREFIX}u"));
    let request = zaseo
        .daemon
        .next_request("workspace.archive.undo.request")
        .await;
    let back = workspace("demo-space", zaseo.repo.path().to_str().unwrap());
    let update = json!({"kind": "upsert", "workspace": back});
    zaseo.daemon.send("workspace_update", &update);
    let done = json!({"workspaceId": "demo-space", "accepted": true, "error": null});
    zaseo
        .daemon
        .respond(&request, "workspace.archive.undo.response", done);
    zaseo.see("demo-space is back").await;
    zaseo.see("demo-chat").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_in_a_message_goes_to_the_terminal() {
    let mut zaseo = Zaseo::start().await;
    let path = zaseo.repo.path().join("shot.png");
    image::RgbImage::new(16, 34).save(&path).unwrap();
    let request = zaseo
        .daemon
        .next_request("fetch_agent_timeline_request")
        .await;
    let text = format!("Look:\n\n![Image](file://{})", path.display());
    let entry = json!({"item": {"type": "assistant_message", "text": text}, "seqEnd": 1});
    zaseo.daemon.respond(
        &request,
        "fetch_agent_timeline_response",
        json!({"agentId": "demo-chat", "direction": "tail", "epoch": "e", "entries": [entry]}),
    );
    zaseo.receive("\x1b_Ga=t,f=100,t=d,q=2,i=1,").await;
    zaseo.receive("\x1b_Ga=p,U=1,q=2,i=1,c=2,r=2").await;
    zaseo
        .see("\u{10eeee}\u{305}\u{305}\u{10eeee}\u{305}\u{30d}")
        .await;
    zaseo.type_text(&format!("{PREFIX}q"));
    zaseo.receive("\x1b_Ga=d,d=I,q=2,i=1\x1b").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_shown_edited_and_committed() {
    let zaseo = Zaseo::start().await;
    zaseo.type_text(&format!("{PREFIX}g"));
    zaseo.see("Changes 1").await;
    zaseo.see("main.txt src").await;
    // The diff opens in Neovim.
    zaseo.type_text("jo");
    zaseo.see("main.txt (diff)").await;
    zaseo.see("added").await;

    zaseo.type_text(&format!("{PREFIX}gO"));
    zaseo.see("needle").await;
    zaseo.type_text("ggdd:w\r");
    zaseo.no_longer_see("alpha").await;
    let saved = zaseo.repo.path().join("src/main.txt");
    assert_eq!(std::fs::read_to_string(saved).unwrap(), "needle\nadded\n");

    zaseo.type_text(&format!("{PREFIX}gX"));
    zaseo.see("☑").await;
    zaseo.type_text("isecond commit\r");
    zaseo.see("Committed").await;
    zaseo.see("No changes").await;
    let subject = zaseo.repo.git(&["log", "-1", "--format=%s"]);
    assert_eq!(subject.trim(), "second commit");
    zaseo.type_text("\t");
    zaseo.see("second commit").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn files_changed_elsewhere_show_by_themselves() {
    let zaseo = Zaseo::start().await;
    zaseo.type_text(&format!("{PREFIX}g"));
    zaseo.see("Changes 1").await;
    // Watching starts in the background.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    zaseo.repo.write("other.txt", "new\n");
    zaseo.see("Changes 2").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_leads_into_the_file() {
    let zaseo = Zaseo::start().await;
    zaseo.type_text(&format!("{PREFIX}/needle"));
    zaseo.see("1 result in 1 file").await;
    zaseo.type_text("\rjo");
    zaseo.see("alpha").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cmd_p_finds_a_file_from_the_editor_in_iterm() {
    let zaseo = Zaseo::start().await;
    zaseo.see("demo-space").await;
    zaseo.type_text(&format!("{PREFIX}l{PREFIX}l"));
    // cmd-p, as iTerm2 names it while the Korean input source is on.
    zaseo.press_in_iterm("0x3154-0x100000");
    zaseo.type_text("zebra");
    zaseo.see("Nothing matches").await;
    // cmd-a, so that what is typed next replaces it.
    zaseo.press_in_iterm("0x3141-0x100000");
    zaseo.type_text("main");
    zaseo.see("main.txt  src").await;
    zaseo.type_text("\r");
    zaseo.see("needle").await;

    zaseo.press_in_iterm("0x50-0x120000");
    zaseo.see("Run a command").await;
    zaseo.type_text("copy the line down\r");
    zaseo.no_longer_see("Run a command").await;
    zaseo.press_in_iterm("0x73-0x100000");
    zaseo
        .see_file("src/main.txt", "alpha\nalpha\nneedle\nadded\n")
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shell_runs_in_the_workspace() {
    let zaseo = Zaseo::start().await;
    zaseo.type_text(&format!("{PREFIX}t"));
    zaseo.see(" Terminal ").await;
    zaseo.type_text("echo $((6 * 7))-$(ls)\r");
    zaseo.see("42-src").await;
    zaseo.type_text("exit\r");
    zaseo.no_longer_see(" Terminal ").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_gives_the_terminal_back_and_remembers_the_layout() {
    let mut zaseo = Zaseo::start().await;
    zaseo.see("demo-space").await;
    zaseo.type_text(&format!("{PREFIX}1"));
    zaseo.no_longer_see("Workspaces").await;
    zaseo.type_text(&format!("{PREFIX}q"));
    assert!(zaseo.wait_for_exit().await);
    assert!(!zaseo.contents().contains("ctrl-a ? help"));
    assert_eq!(zaseo.iterm_mappings(), json!({}));
    let state = zaseo.home.path().join("state/zaseo/state.json");
    let state: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(state).unwrap()).unwrap();
    assert_eq!(state["panes"], json!(["chat", "panel", "editor"]));
}

/// An interactive shell on our terminal takes it away from us.
#[tokio::test(flavor = "multi_thread")]
async fn the_users_shell_runs_away_from_the_terminal() {
    let script = "echo \"terminal: $(ps -o tty= -p $$)\" >&2; exit 1";
    let zaseo = Zaseo::start_with_shell(script).await;
    zaseo.see("demo-chat").await;
    zaseo.type_text(&format!("{PREFIX}r"));
    zaseo.see("terminal: ?").await;
}
