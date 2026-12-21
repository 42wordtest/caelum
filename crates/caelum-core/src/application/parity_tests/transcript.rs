use super::*;

#[test]
fn rendered_media_hides_reminders_but_preserves_literal_code_and_unicode() {
    let input="Keep café  \n<system-reminder>secret ![hidden](secret.png)</system-reminder>\n![visible](image.png)\n```md\n![literal](code.png)\n<system-reminder>literal</system-reminder>\n```\n`![inline](inline.png)`\n";
    let shown = presentation::visible_text(input);
    assert!(shown.starts_with("Keep café  \n"));
    assert!(!shown.contains("secret"));
    assert!(shown.contains("![literal](code.png)"));
    assert!(shown.contains("<system-reminder>literal</system-reminder>"));
    assert!(shown.contains("`![inline](inline.png)`"));
    let media = presentation::markdown_media(input);
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].source, "image.png");
    assert_eq!(
        presentation::visible_text("Answer<system-reminder>unfinished"),
        "Answer"
    );
}

#[test]
fn reminder_fragments_never_enter_presented_rows_or_copied_text() {
    let mut c = Conversation::default();
    for ch in "<system-reminder>secret ![private](private.png)</system-reminder>".chars() {
        c.apply(
            Provider::Codex,
            "item/agentMessage/delta",
            &json!({"itemId":"answer","delta":ch.to_string()}),
        );
        let entry = &c.entries[0];
        assert_eq!(presentation::entry_text(entry), "");
        assert!(!presentation::entry_visible(entry));
        assert!(presentation::markdown_media(&entry.text).is_empty());
    }
    c.apply(
        Provider::Codex,
        "item/agentMessage/delta",
        &json!({"itemId":"answer","delta":"Visible café"}),
    );
    assert_eq!(presentation::entry_text(&c.entries[0]), "Visible café");
    assert!(
        c.entries[0].text.contains("secret"),
        "presentation must retain provider records"
    );
    c.history(Provider::OpenCode, &[
        json!({"id":"synthetic","type":"synthetic","text":"<system-reminder>secret status</system-reminder>"}),
        json!({"id":"user","type":"user","text":"```xml\n<system-reminder>literal</system-reminder>\n```\n    <system-reminder>indented code</system-reminder>\n`<system-reminder>inline</system-reminder>`"}),
    ], false);
    let literal = c
        .entries
        .iter()
        .find(|e| e.kind() == EntryKind::User)
        .unwrap();
    assert!(presentation::entry_text(literal).contains("indented code"));
    assert!(presentation::entry_text(literal).contains("literal"));
    assert!(presentation::entry_text(literal).contains("inline"));
    assert!(c
        .entries
        .iter()
        .filter(|e| e.kind() == EntryKind::Status)
        .all(|e| !presentation::entry_visible(e)));
}

#[test]
fn image_prompt_history_adopts_the_optimistic_user_message_once() {
    let image = Attachment::image("screenshot.png".into(), b"\x89PNG\r\n\x1a\n").unwrap();
    for provider in [Provider::Codex, Provider::OpenCode] {
        let prompt =
            super::super::composer::with_context("Describe this", std::slice::from_ref(&image));
        let mut conversation = Conversation::default();
        conversation.optimistic("local-prompt".into(), prompt);
        let message = match provider {
            Provider::Codex => json!({
                "status":"completed",
                "items":[{"id":"user-message", "type":"userMessage", "content":[
                    {"type":"text", "text":"Describe this"},
                    {"type":"image", "url":image.content.clone(), "name":image.path.clone()}
                ]}]
            }),
            Provider::OpenCode => json!({
                "id":"user-message", "type":"user", "text":"Describe this",
                "files":[{"mime":"image/png", "uri":image.content.clone(), "name":image.path.clone()}]
            }),
            Provider::Antigravity => unreachable!(),
        };
        if provider == Provider::Codex {
            conversation.apply(
                provider,
                "item/started",
                &json!({"item":message["items"][0].clone()}),
            );
            assert_eq!(conversation.entries.len(), 1, "live event {provider:?}");
        }
        conversation.history(provider, &[message], false);

        assert_eq!(conversation.entries.len(), 1, "{provider:?}");
        let entry = &conversation.entries[0];
        assert_eq!(entry.kind(), EntryKind::User);
        assert_eq!(presentation::entry_text(entry), "Describe this");
        assert_eq!(entry.media.len(), 1, "{provider:?}");
        assert_eq!(entry.media[0].source, image.content);
    }
}

fn refresh_transcript(app: &mut Workspace, data: &[serde_json::Value]) {
    app.refresh(0);
    let (request, command) = app
        .commands()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::Resume(_)))
        .unwrap();
    let Command::Resume(key) = command else {
        unreachable!()
    };
    app.apply(Event::Completed(
        request,
        Ok(Reply::Session(Summary {
            key,
            title: "Image conversation".into(),
            working: false,
            updated_at: None,
            parent_id: None,
            options: Options::default(),
        })),
    ));
    for (request, command) in app.commands() {
        let reply = match command {
            Command::History(..) => Reply::History(caelum_protocol::SessionHistoryPage {
                data: data.to_vec(),
                next_cursor: None,
                is_working: Some(false),
                model: None,
                effort: None,
                agent: None,
            }),
            Command::Inbox(_) => Reply::Inbox(Vec::new()),
            Command::Shells(_) => Reply::Shells(Vec::new()),
            _ => continue,
        };
        app.apply(Event::Completed(request, Ok(reply)));
    }
}

#[test]
fn image_history_can_arrive_before_delivery_without_claiming_an_identical_send() {
    let mut app = workspace();
    let image = Attachment::image("Pasted image.png".into(), b"\x89PNG\r\n\x1a\n").unwrap();
    app.sessions[0].attachments.push(image.clone());
    assert!(app.send(0, "Describe".into()));
    let (request, Command::Send(_, _, _, _, Some(id), ..)) = app.commands().pop().unwrap() else {
        panic!("expected a prompt with a message ID");
    };
    app.apply(Event::Completed(request, Ok(Reply::Done)));

    let other = json!({"id":"msg_other","type":"user","text":"Describe",
        "files":[{"name":image.path,"uri":image.content}]});
    refresh_transcript(&mut app, std::slice::from_ref(&other));
    let entries = &app.sessions[0].conversation.entries;
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|entry| entry.optimistic()));

    let mine = json!({"id":id,"type":"user","text":"Describe",
        "files":[{"name":image.path,"mime":"image/jpeg","data":"/9j/"}]});
    refresh_transcript(&mut app, &[other, mine]);
    app.apply(opencode(
        "session.inbox.enqueued",
        json!({"sessionID":"session-0","inboxID":id,
            "item":{"type":"user","payload":{"text":"Describe"}}}),
    ));
    app.apply(opencode(
        "session.inbox.delivered",
        json!({"sessionID":"session-0","inboxID":id}),
    ));
    assert!(app.sessions[0].inbox.items.is_empty());
    let entries = &app.sessions[0].conversation.entries;
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| !entry.optimistic()));
    assert_eq!(entries[0].media[0].source, image.content);
    assert_eq!(entries[1].media[0].source, "data:image/jpeg;base64,/9j/");
}

#[test]
fn image_inbox_delivery_keeps_one_row_per_send_even_after_reencoding_and_refresh() {
    for (text, count) in [("Describe this café ", 1), ("", 1), ("Compare these", 2)] {
        let mut app = workspace();
        let captured = (0..count)
            .map(|index| {
                let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
                bytes.push(index as u8);
                let mut image = Attachment::image("screenshot.png".into(), &bytes).unwrap();
                image.id = format!("captured-image-{index}");
                image
            })
            .collect::<Vec<_>>();
        let context = Attachment::new("src/main.rs".into(), "fn main() {}".into(), None, false);
        // Send the very same images twice. On the second send OpenCode
        // converts a PNG to JPEG, retaining its original filename.
        let mut reencoded = captured.clone();
        reencoded[0] = Attachment::image("screenshot.png".into(), b"\xff\xd8\xff").unwrap();
        let mut history = Vec::new();
        let turns = [
            (text, captured.as_slice()),
            (text, reencoded.as_slice()),
            ("Follow up", &[]),
            ("Follow up", &[]),
        ];
        for (turn, (text, returned)) in turns.into_iter().enumerate() {
            if !returned.is_empty() {
                app.sessions[0].attachments.extend(captured.clone());
                if count > 1 {
                    app.sessions[0].attachments.push(context.clone());
                }
            }
            assert!(app.send(0, text.into()));
            let commands = app.commands();
            let [(request, Command::Send(_, prompt, _, _, Some(id), ..))] = commands.as_slice()
            else {
                panic!("expected exactly one send");
            };
            let (provider_text, images) = crate::application::provider_prompt(prompt);
            if !returned.is_empty() {
                assert_eq!(images, captured);
            }
            let files = returned
                .iter()
                .map(|image| {
                    let uri = image.content.strip_prefix("data:").unwrap();
                    let (mime, data) = uri.split_once(";base64,").unwrap();
                    json!({
                        "mime":mime, "data":data,
                        "source":{"type":"inline"}, "name":image.path,
                    })
                })
                .collect::<Vec<_>>();
            let at = app.sessions[0]
                .conversation
                .entries
                .last()
                .unwrap()
                .started_at
                .unwrap()
                + 1;
            // An inbox receipt can precede the actual image data in history.
            let receipt = if turn == 0 && text.is_empty() {
                &[][..]
            } else {
                files.as_slice()
            };
            app.apply(opencode(
                "session.inbox.enqueued",
                json!({
                    "sessionID":"session-0", "inboxID":id,
                    "item":{"type":"user", "payload":{"text":provider_text,"files":receipt}},
                }),
            ));
            app.apply(opencode(
                "session.inbox.delivered",
                json!({
                    "sessionID":"session-0", "inboxID":id,
                }),
            ));
            app.apply(Event::Completed(*request, Ok(Reply::Done)));
            let conversation = &app.sessions[0].conversation;
            assert_eq!(
                conversation.entries.len(),
                turn * 2 + 1,
                "delivery of turn {turn}"
            );
            assert!(conversation.entries.iter().all(|entry| !entry.optimistic()));
            let entry = conversation.entries.last().unwrap();
            assert_eq!(entry.id, format!("opencode-{id}"));
            assert_eq!(presentation::entry_text(entry), text);
            let attached = split_context(&entry.text).1;
            assert_eq!(
                attached
                    .iter()
                    .filter(|a| a.kind == AttachmentKind::Image)
                    .count()
                    + entry.media.len(),
                images.len()
            );
            for image in &images {
                assert_eq!(
                    attached
                        .iter()
                        .filter(|a| a.content == image.content)
                        .count(),
                    1
                );
            }
            if returned.len() > 1 {
                assert!(attached.contains(&context));
            }

            let answer = format!("msg_answer_{turn}");
            app.apply(opencode(
                "session.text.delta",
                json!({
                    "sessionID":"session-0", "assistantMessageID":answer, "delta":"Answer",
                }),
            ));
            app.apply(opencode(
                "session.text.ended",
                json!({
                    "sessionID":"session-0", "assistantMessageID":answer, "text":"Answer",
                }),
            ));
            app.apply(opencode(
                "session.execution.succeeded",
                json!({"sessionID":"session-0"}),
            ));
            history.extend([
                json!({"id":id,"type":"user","text":provider_text,"files":files,"time":{"created":at}}),
                json!({"id":answer,"type":"assistant","content":[{"type":"text","text":"Answer"}],"finish":"stop"}),
            ]);
            for _ in 0..2 {
                refresh_transcript(&mut app, &history);
                let entries = &app.sessions[0].conversation.entries;
                assert_eq!(entries.len(), (turn + 1) * 2, "refresh after turn {turn}");
                assert!(entries.iter().all(|entry| !entry.optimistic()));
                for (entry, expected) in entries.iter().step_by(2).zip([&captured, &reencoded]) {
                    assert_eq!(entry.media.len(), count);
                    let attached = split_context(&entry.text).1;
                    assert!(attached.iter().all(|a| a.kind != AttachmentKind::Image));
                    for (media, image) in entry.media.iter().zip(expected) {
                        assert_eq!(media.source, image.content);
                    }
                    if count > 1 {
                        assert_eq!(attached, std::slice::from_ref(&context));
                    }
                }
            }
        }
    }
}
