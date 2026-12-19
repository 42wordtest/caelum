# Where Caelum loses your place

The [first audit](workspace-audit.md) found three immediate fixes. This pass follows one working session: **start a draft, check a second project, monitor its work, then bring a line of evidence back to the draft**. A selected tab, an active editor and a selected diff line each make a promise about what the next input will do. Three of those promises break in native replays.

## Priority

These are judgments about likely exposure, not usage statistics. In order of design value:

| Task | Exposure | Severity | Comprehension | Efficiency | Consistency gap | Confidence | Potential |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Switch projects by pointer | Frequent | High | High | High | High | High | High |
| Return to an editor | Frequent | High | High | High | High | High | High |
| Review a selected line | Frequent in review | High | High | High | High | High | High |
| Start a project or draft | Every new task | Medium | Medium | High | Medium | High | High |
| Read while directing workers | Busy turns | Medium | Medium | Medium | Medium | High | Medium |

## A tab can close under a stationary pointer

![A fixed point in the website tab moves over a different tab after selection; Ctrl+Tab and Space disagree about the active thread](previews/continuity-input.png)

**63–65 · Observation.** `thread-tabs`, 1512 × 950. One tap at (694, 22) at 0.35 s selects website. Its left edge moves from 620 to 429 as the first tab trades a conversation title for a project name. A second tap at the same point at 0.55 s **closes website** and activates Workshop. At 0.90 s instead, it activates Workshop with website still open. These are separate runs. The markers locate the input, not a reconstruction of the moving close target. Of 13 sampled x positions from 638 to 705, all selected website on one tap; five closed it on two taps 200 ms apart. Both themes agreed. This removes a tab, not the underlying session.

**Why it matters.** The tab strip gives a precise title when selected and a useful project map at rest. The price of trading one for the other is that the same location can point to three actions. **Compare** fixed allocation across tabs with holding their actual widths only while the pointer works in the strip. **Pass:** the same taps stay on website, an intentional close still works, and leaving reveals the full active title. Preserve drag, grouping, pins and the seven-tab fit.

**66–67 · Observation.** `thread-tabs`, 800 × 620 and 1512 × 950. Press `t-local-4` at 0.25 s, Ctrl+Tab at 0.80 s. Caelum is selected but `t-local-4` retains focus. Space at 1.20 s **returns to website**. In a separate replay, append ` continued` after returning: the initial `My draft` survives but the new text is absent. After switching with an arrow, Ctrl+Tab can also leave a visible focus ring on the old tab.

**Why it matters.** A typist can lose their next words. Keyboard users should also be able to stay in the tab strip. **Compare** always sending shortcuts to the composer with preserving deliberate keyboard navigation. **Pass:** typing reaches the selected draft on the first keystroke, arrows still traverse tabs, and the focused tab never belongs to the previous project. Check independent selections, undo, switcher, questions and guarded surfaces.

## Review has two incompatible entry points

![Review from the transcript resets to the first file; Review all in the inspector keeps the second file and selected line](previews/continuity-review.png)

**68–73 · Observation.** `turn-summary`, 1280 × 1000. Open the file index at 0.20 s, the second row at 0.45 s and select the added line via the gutter (875, 216) at 0.95 s. Choose either action at 1.35 s. **Review** in the transcript starts again at `session.rs`, offering **Add patch** for the second file. **Review all** in the inspector stays on `composer.rs` and offers **Add selection**. The latter attaches just the recorded line. Both lead to the same three-file page.

**Why it matters.** Taking the wrong route can turn a line into a whole patch. At 800 pt, single-file review already takes over the window, so even moving to the next file means leaving the single-file view. The immutable patch, chronological preview and return to the originating row are valuable. **Compare** going straight to the full review at the chosen file with keeping an individual file at full width and moving between siblings there. **Pass:** one unambiguous route to widen the current review; the selected line, file, session and draft follow it. No penalty for a one-file turn.

## Starting and monitoring compete with the text

![The Home editor moves when suggestions disappear. Expanded tasks and messages leave little of the conversation visible.](previews/continuity-space.png)

**74–75 · Observation.** The [empty destination picker](workspace-audit.md#4-the-first-project-is-hidden-behind-an-empty-search) makes opening a folder a three-press detour. With a project selected, typing one line in `home` removes the starter. The editor moves down 21 pt at 800 × 620 and 23 pt at 1280 × 1000. Deleting the line reverses the movement. Nothing wrapped. A useful suggestion has become part of the centring calculation.

**Why it matters.** A first-time user needs a way in; a returning user needs a steady place to type. **Compare** putting Open folder in the first picker with making it the first Home action. Centre the draft independently of transient actions. **Pass:** at most two presses to the system chooser, cancellation preserves the draft, sending without a folder stays possible, and entering or deleting a short line leaves the caret baseline and Send fixed.

**76–77 · Observation.** In `thread-subagents`, open tasks, then queued messages. The 325 pt composer grows to 391 pt. Between the 48 pt titlebar and the composer only 163 pt remain. The two scrollers work independently, the request comes first and Stop stays fixed. The generic **Working…** line contributes little alongside the more specific counts.

**Compare** showing three tasks instead of four with sharing a heading between tasks and queue when space permits. **Pass:** gain a line of reading space without losing the waiting task, the queue, specific foreground progress or a direct action. Test opening and escaping each list separately.

## Method

Control: [5414af37](https://github.com/caelurium/caelum/commit/5414af37) from [#716](https://github.com/caelurium/caelum/pull/716). The plates use crops of 2× native macOS fixtures. The observations above come from 188 state captures and 156 tab hit tests with fresh fixture state, including dark and light appearances. Each `tap` is a point input, each keyed press uses the element's centre. Use the [same capture procedure](workspace-audit.md#reproduce) with `--at 2.4`. Wide tab samples: x = 638, 653, 662, 665, 670, 675, 681, 688, 692, 694, 698, 702, 705; y = 22. The gesture timings are simulated, not measured latency. Replays establish reachability and state transitions; how often a person encounters them is unknown.

## Competing layouts

Two experimental native builds, matched by fixture, window, appearance and task. The comparisons below show the trade-offs **before** choosing an implementation. Each comparison uses the corresponding control above. The crops preserve the same point scale. The letter is local to each experiment.

### Project switching

![Seven equal slots versus holding measured slots while the pointer is in the strip. Two keyboard return policies.](previews/continuity-targets.png)

**78–83 · Same seven threads, same keyed click, then move to (700, 409).** A gives each tab 146 pt at 1512. Stable, but the active title gets only 88 pt and the website task stays “Ship the…” even after leaving. B keeps the tab at x=620 for as long as the pointer is in the strip. The short “Ship…” and the gap left by the previous title are the costs. Leaving restores the full title. Repeating the control's coordinates in B, all 13 wide samples kept website selected at both 200 and 550 ms in both themes. At 800 the twelve points inside the tab body still select it; x=530 is inside Close before the very first click.

**84–87 · Two kinds of return.** Click website, Left, Ctrl+Tab. Both select website. A moves focus into the composer. B keeps the focus ring on the active tab so another arrow still works. In a separate trial, start a draft, click website, Ctrl+Tab, paste ` continued`. Both append it in the original editor. The focus results come from the element trees; the keyboard row also varies tab sizing.

### Starting a project

![Open folder inside the empty chooser or directly below the Home editor. Starting a draft without moving the editor.](previews/continuity-drafts.png)

**88–91 · New user, no folders.** A puts the action in the picker, two presses to the system chooser. B puts it in the space normally used for checkout suggestions, one press. The second row opens **No project** in both. A makes that picker useful even without recent destinations. B exposes the folder action before a user discovers the picker. **92–93 · Returning user.** Reserving the starter space in B holds the first line at y=308 and Send at y=358 throughout type, select all and delete at 800. No invisible button remains.

### Reading while agents run

![A smaller task list compared with a shared header, before and after opening queued messages](previews/continuity-tasks.png)

**94–97 · Same eight tasks and two queued messages.** A caps the list at three rows. It saves 28 pt even with both lists open but hides the fourth task. B shares the heading, saves 30 pt even with tasks folded and shows four rows when open. At 800 the completed count moves to the tooltip. B has a serious interaction cost: opening the queue relocates the toggle. Focus lands on **Inspect all**, and Escape then closes the task list instead of the queue. The static screenshot alone misses that failure.

### Reading the next recorded change

![Always showing all files versus paging through recorded changes in a full-width diff](previews/continuity-siblings.png)

**98–100 · Open the second file at 800.** A highlights it in the full review. Every path is one click away, with 532 pt left for code. B steps through the captured files within the single-file view, keeping 776 pt for code and one attachment target. One press reaches `theme.rs`. For a file many places away, B still requires **Review all**. Neither experiment by itself resolves the contradictory review actions on wide windows.
