# Automations: from first schedule to failed run

**Start with the result.** The app already knows why a run failed, whether there is a checkout to inspect and which permission a template requests. In a compact window it gives more space to marking an item read than to answering those questions.

## Evidence and priorities

Native desktop at [v0.1.311](https://github.com/caelurium/caelum/tree/27d30a61), built from `27d30a61`. I captured the ten automation previews and replayed 38 states in light and dark at 800 × 620 and 1280 × 1000. These are crops of the 2× Rune captures at one pixel per logical point. The sidebar takes 312 pt and the titlebar 48 pt. Coordinates below are window-relative. The original frames, scripts and element trees are separate from the plates.

Scores are design judgments, 1 (low) to 5 (high). Frequency is an estimate, not usage data. Confidence concerns the observed problem; the proposed improvements are hypotheses.

| Task | Frequency | Severity | Comprehension cost | Effort | Inconsistency | Confidence | Potential | Priority |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Understand a failure and open the right evidence | 5 | 5 | 5 | 4 | 4 | 5 | 5 | P0 |
| Review permissions and save a schedule | 4 | 5 | 4 | 5 | 4 | 5 | 5 | P0 |
| Keep a filtered Inbox while investigating | 4 | 3 | 4 | 4 | 5 | 5 | 4 | P1 |
| Check a definition before running it | 4 | 3 | 4 | 3 | 3 | 4 | 4 | P1 |
| Start a first automation | 2 | 3 | 4 | 3 | 3 | 4 | 5 | P1 |

## Inbox and recovery

![Inbox, missing VM evidence after scrolling, reselecting a filtered Inbox and wide rows](previews/automations-triage.png)

**01, 05 · Read a failure.** The first result starts at y=209, after three rows of controls. Five of six rows fit completely. The failed VM result gets 296 of the available 448 pt; its siblings get different widths because Mark read, Mark unread and Cancel vary. The reason for *Fix failing CI* cuts off before “locked by another checkout”. This run has no checkout to open. Hover reveals the reason but covers other rows. Keep the written statuses and direct route to a retained session. Test a fixed action area against a result-first row with inline disclosure. Success: read the full cause by keyboard without launching a session, and reach the retained checkout in one press.

**02 · Missing evidence.** Pressing *Nightly VM audit* with no saved files leaves the user in the correct workspace. But the alert starts at y=658, below the 620 pt window. Here it is after scrolling 90 pt; New automation has scrolled away. Keep the safeguard against opening an unrelated session. Test a visible error next to the list controls. Success: see the failure without scrolling and recover without losing the filter.

**03–04 · Keep scope.** Select Failed, then press the already-selected Inbox. Three matching runs become six. Visiting Manage and returning also clears the filter. The distinction between definition, project and result filters is useful. Test a stable switcher with explicit filter changes. Success: both routes retain the same three IDs; filtering to an empty result has an obvious way back. The active run is third in this fixture; the live [snapshot](../../crates/caelum-core/src/automations/service.rs) already sorts active runs first. Do not infer a production sorting fault from that difference.

## Create and edit

![Initial and scrolled schedule, Boat connection barrier and wide cron field](previews/automations-editing.png)

**06–07, 10 · Verify a weekday schedule.** Before scrolling, the cron expression is visible but Provider starts at y=633, Permission at 819 and Create at 903. The form spends three lines explaining UTC scheduling without translating `0 9 * * 1-5`. Wide fields jump between 280, 928 and 232 pt. The prompt and direct cron editing are strengths. Compare a short aligned form with a separate settings column. Success: at 800 pt see the prompt, schedule meaning, target, permission and save action together for this example. A longer prompt must remain editable.

**08–09 · Resolve a blocked save.** The VM choice is visible, but Check Boat connection starts at y=704 and its explanation at 840. The availability check correctly distinguishes remote from local providers. Keep it and bring the reason and remedy together. Cancel after editing the first definition returned focus to `nav-provider` in the sidebar; it should return to the originating control.

## First use and management

![Empty Inbox and template menu, Manage and its actions, two empty filtered lists](previews/automations-setup.png)

**11–12, 15–16 · Start or resume.** Before the first automation, after filtering to Queued and after restoring the last archived failure, the page says “No results”. Only one of those situations calls for a template. Six usable templates are behind New automation → Template. Try showing real starters on first use with the trigger and write permission visible before selection. Success: open a populated, unsaved draft in one press; a filtered Inbox must never masquerade as first use.

**13–14 · Check before running.** Manage groups by project, keeps Run directly available and shows the next scheduled time. A paused job and an event listener are distinguishable. Nothing says whether the job is already running or last failed until the user opens **… → Run history**. Try aligning the trigger and execution details with a direct route through the latest activity. Success: identify running, failed and paused definitions and open just their history without going through a menu.

These replays exercise offline fixtures. They cannot establish how often people miss a failure or how quickly they learn a new layout. The connection, checkout and VM actions are not live provider runs.
