# Web UI usability and performance follow-up

Status: Proposed tasks from the Web UI review. No implementation or browser
performance measurements are claimed.

## Scope and order

Improve the [built-in Web client](../design/14-web-client.md) and the desktop
workspace that shares its assets. Start with draft isolation, Effort feedback,
and the composer input path. Then improve keyboard and touch interactions,
followed by transcript rendering and appearance. Update misleading session
copy alongside the draft work.

Keep the existing native HTML, CSS, and JavaScript client. No new dependencies,
server API changes, or changes to run recovery, authorization, or delivery
semantics are planned.

## First pass: prevent lost work and clarify outcomes

### WEB-01 · Keep drafts isolated by conversation

- [ ] In [`app.js`](../../crates/nxa-server/web/app.js), unify draft handling
      across `openSavedSession`, `leaveCurrentSession`, `showParkedSession`,
      and the new-session and project actions. The current paths can clear a
      text-only draft without warning or leave it in another conversation.
- [ ] Keep text, attachments, and the selected Skill together in bounded
      window memory. Use the session ID for bound conversations and give
      unbound drafts an explicit owner. If an unbound draft cannot be retained
      and reopened, ask before discarding it. Do not persist attachments or
      draft text across reloads as part of this task, and do not restore
      one-shot authorization to let Helpers edit files as part of a draft.
- [ ] Verify that switching A → B → A restores A's exact draft and never puts it
      in B. Cover idle and running sessions, a text-only unbound draft,
      attachment-only and Skill-only drafts, and cancelling a discard action.
      A failed submission must not overwrite a newer draft or restore input
      into another conversation.

### WEB-02 · Show Effort save feedback in the model menu

- [ ] Route the existing Thinking save through a shared handler so both
      Settings and the model menu can display its result. In the menu, label
      the control as the global default for new sessions and distinguish it
      from the effective value when a provider or model overrides it.
- [ ] Verify pending, success, and rejection at the point of interaction. A
      rejected save keeps the previously saved value visible and allows an
      explicit retry. Do not duplicate writes, change override precedence, or
      imply that an active run adopted the new setting.

### WEB-03 · Avoid workspace-wide updates on each keystroke

- [ ] Give ordinary composer input a narrow update path for Send, Queue,
      Steer, and suggestions. Keep configuration, sidebar, approval, and
      tool-mode updates tied to state changes that affect them rather than
      invoking all of `updateControls` on each input event.
- [ ] Verify that typing does not traverse or rewrite unrelated controls.
      Preserve Send/Queue/Steer availability, `/` and `@` suggestions, and
      IME composition behavior. Compare typing on the same long-session-list
      fixture before and after, and report the browser and observed input
      latency rather than assuming a user-visible speedup.

## Second pass: keyboard and touch

### WEB-04 · Keep focus inside open overlays

- [ ] In the [`Web assets`](../../crates/nxa-server/web/), make the mobile
      sidebar isolate focus from the workspace while open, without changing
      the desktop sidebar. Use a native modal dialog for image previews with
      an accessible name and a visible close button.
- [ ] Verify Tab, Shift+Tab, and Escape. Dismissing either overlay restores
      focus to its opener; selecting a destination in the sidebar moves focus
      there instead. Test opening Settings from the drawer, previews from both
      the transcript and composer, and resizing across the drawer breakpoint.

### WEB-05 · Make Queue and Steer unambiguous

- [ ] Show a visible **Queue** label whenever the primary action would enqueue
      a prompt, including when paused items are already waiting. Distinguish
      it from **Steer**, which targets the current run at its next safe model
      boundary. The difference must remain visible after typing starts and
      must not rely on hover.
- [ ] Explain unavailable Steer actions before submission, including when an
      image is attached. Verify on a narrow touch viewport that Queue, Steer,
      and Stop remain reachable; preserve the existing [delivery
      rules](13-session-prompt-queue.md) and Enter/Shift+Enter behavior.

## Third pass: transcript and appearance

### WEB-06 · Preserve reading state while replies stream

- [ ] Stop replacing the entire Markdown subtree on each live refresh.
      Preserve completed blocks and re-render the portion whose interpretation
      can still change. Preserve the bounded plain-text fallback and the
      final Markdown behavior.
- [ ] With a scripted long reply, verify that selecting completed text or
      explicitly loading an image is not undone by later chunks or
      finalization. Check scrolling both at the latest reply and farther up,
      as well as incomplete fences and tables across chunk boundaries.
      Keep the existing explicit consent requirement for external images.

### WEB-07 · Improve transcript legibility with wallpaper

- [ ] In [`app.css`](../../crates/nxa-server/web/app.css), give the transcript
      reading column an optional, adjustable surface over the wallpaper.
      Leave the no-wallpaper appearance unchanged.
- [ ] Check body text, links, tables, and code on light, dark, and busy images
      in both light and dark schemes. Check contrast against the composited
      surface, not just the palette tokens. Use the [workspace
      screenshot](../images/web.png) as a reference, not as test evidence.

### WEB-08 · Make Appearance sections easy to reach

- [ ] In [`index.html`](../../crates/nxa-server/web/index.html), add
      in-panel navigation to **Text and layout**, **Color palette**, and
      **Background** without changing preference storage or splitting the
      settings into new pages.
- [ ] Verify that keyboard and touch users can reach the background dim
      control directly from the top of Appearance without scrolling through
      all theme cards. Section jumps must stay inside the settings dialog and
      keep focused controls visible.

## Small copy fix to ship with WEB-01

### WEB-09 · Describe history and reconnect behavior accurately

- [ ] Make the new-session prompt conditional on persistence and the state of
      the current conversation. In About and the Web design notes, distinguish
      saved history, reattaching to a run that is still active, and events
      missed while disconnected. Do not imply that starting a new session
      cancels a previous run, that history always exists, or that missed
      events are always replayable.
- [ ] Verify wording with persistence enabled and disabled, after reload with
      a surviving run, and after a failed reattachment. Keep unknown outcomes
      distinct from confirmed failure or completion.

## Validation

- Add focused regressions to the existing Web Node suite and run
  `node --test crates/nxa-server/tests/web_*.mjs` for implementation changes.
- Use browser checks for actual focus order, narrow touch layouts, zoom,
  IME composition, wallpaper contrast, and streaming selection and scroll
  behavior. Use local fixtures without a paid provider. Include Chromium and
  WebKit where available, and report untested environments explicitly; DOM
  doubles do not certify these behaviors.
- Update the [Web client design](../design/14-web-client.md) when observable
  behavior changes. Follow the [testing guide](../testing.md) if embedded
  asset serving or server behavior changes.
