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

## Comparing two layouts

I built both layouts in the desktop app. Each pair uses the same project, data, task, theme, window and crop. In 17–18 I filtered to Failed to remove differences in active-run ordering. In 21–22 I chose the same event template so that schedule controls would not affect the comparison. The dimensions below come from the native element trees; the preferences are design judgments.

![The same three failures arranged by status or by name, and the same six starters as one list or two groups](previews/automations-study-reading.png)

**17–18 · Which run failed and why?** A lines up the outcomes on the left. That makes status easy to compare, but in this filter it repeats “Failed” three times before you get to a name. The project disappears and the action strip narrows the explanation. B starts with the name, keeps the project and puts actions above the explanation. Both cut off the checkout lock. I kept B's reading order, aligned the status and action columns, and allowed two lines for failures. A successful result still gets one line.

**19–20 · Find a starter that can change files.** The flat list ends at y=531. Grouping by trigger costs 43 pt, but the sixth option still fits at y=574. I chose the groups: they put the three scheduled tasks together for comparison and keep the permission visible in both groups. Whether this helps people find a specific template faster is unmeasured.

![Side-by-side and single-column editors for Fix failing CI, then two ways to edit the same weekday schedule](previews/automations-study-form.png)

**21–22 · Review the prompt and write permission.** A puts execution settings beside the prompt, so the last field ends 144 pt higher. But the columns stretch separately: the gap from the bottom of Name to the top of Prompt is 108 pt, versus 38 pt in B. I chose B's 720 pt form with 232 pt execution controls. It keeps the same order when the window narrows and leaves room for a longer prompt.

**23–24 · Change the time, keep the days.** A translates the expression but still requires editing minute before hour. B makes the time directly editable in the same space. I chose B, with **Custom cron** for more complex schedules. Opening a saved expression only selects a preset if converting it back would produce the exact same string.

## Results in the running app

![Inbox before and after, reselecting Failed, expanded checkout error and missing VM evidence](previews/automations-results.png)

**25–26 · Scan the Inbox.** The first result's name now starts at y=153. All six rows fit, ending at y=573. The same runs appear in both captures; the revised fixture mirrors the live service's active-first order. The checkout-lock reason is readable without hovering. Opening the linked name goes directly to the retained work; expanding the summary leaves the read state alone.

**27–30 · Investigate and return.** Selecting Failed and then Inbox kept the same three run IDs, as did a trip through Manage. Expanding the last run scrolled its checkout and session into view while the filter stayed at y=100. Escape collapsed the details and Return reopened them. A missing VM transcript now produces a dismissible message at y=145 instead of y=658. Dismissing it while filtered kept the three failures.

![Weekday editor and blocked VM setup before and after, switching to custom cron and recovering from an invalid hour](previews/automations-configure.png)

**31–36 · Review and save.** At 800 × 620, Provider, Target and Permission start at y=445. Create stays at y=62 even after pasting twelve lines and scrolling the form. The VM connection explanation and action sit together at y=561. Changing the weekday time to 16:42 produced `42 16 * * 1-5`. Saving `0 30 * * 1-5` kept the expression, reported the invalid hour and left the draft editable. Focusing a field kept the error; editing cleared it.

![First visit, Manage and the same three runs in the selected automation's history, before and after](previews/automations-manage.png)

**37–42 · Start, edit or inspect.** Selecting *Fix failing CI* opens an unsaved draft with **Write worktree**. Cancel returns focus to that template. An empty Queued filter instead offers **Clear filters**. In compact Manage each definition now uses 84 pt rather than 65 pt. This costs a line, but exposes execution permission, the latest outcome and the next run together. Opening *Nightly dependency audit* history took one press instead of two and returned the same three runs.

![Wide Manage, Inbox and first visit showing the same three definitions, six runs and six templates](previews/automations-wide.png)

**43–45 · Use the wider pane.** Manage separates trigger and last activity once the execution line fits. Inbox adds provider and target beside the project. The two template groups move alongside each other. At intermediate widths the three-line Manage layout stays in use until **Write worktree** fits in the wider layout.

The [native preview scenes](../../apps/desktop/preview/capture.py) and [interaction tests](../../apps/desktop/src/tests/automations.rs) cover the main paths. Two issues surfaced only in replay: the last expanded row initially hid its session below the window, and focused text fields swallowed the editor shortcuts. The revised page reveals the expanded row and handles shortcuts before the field, while an open menu gets first use of Escape. Discoverability of the read dot and the history chevron still needs observation with users.
