<!-- Fixture for tests/lib_ui.rs: the sidebar and composer view sources that lib/ui/tests compare against. -->

The sidebar, ported from a TSX app's Sidebar component:

```lsc
pub fn chatHref(id: str) -> str:
  f'/app?discussion=${url.encodeComponent(id)}'

fn row(r: ChatRow, selected: bool) -> ui.Node<Msg>:
  unread = r.unread > 0 and not selected
  sub = if (a := r.agent): (if a.paused: "Paused" else: a.head) else: r.preview
  ui.li(key: r.id):
    .a(
      href: chatHref(r.id)
      on_click: Open(id: r.id)
      aria_current: if selected: .page else: null
      class: [
        "group flex items-center gap-3 rounded-[10px] px-3 py-2.5 outline-none transition-colors duration-[var(--note-duration-fast)]"
        "hover:bg-[var(--note-bg-main-hover)] focus-visible:ring-2 focus-visible:ring-focus"
        if selected: "bg-[var(--note-bg-main-selected)] hover:bg-[var(--note-bg-main-selected)]"
      ]
    ):
      .add(paper.avatar(r.id, r.title))
      .span(class: "flex min-w-0 flex-1 flex-col gap-0.5"):
        .span(class: "flex items-baseline gap-2"):
          .span(r.title, class: ["min-w-0 flex-1 truncate text-[15px] leading-5 text-ink", (if unread: "font-semibold" else: "font-medium")])
          .span(r.time, class: ["flex-none text-[12px] leading-4 tabular-nums", (if unread: "font-semibold text-accent-text" else: "text-ink-3")])
        .span(class: "flex items-center gap-2"):
          if r.working:
            .add(paper.markWord("Working", .pulse, .live, class: "min-w-0 flex-1 font-medium text-accent-text"))
          else:
            .span(if sub == "": " " else: sub, class: ["min-w-0 flex-1 truncate text-[13.5px] leading-5", (if unread: "text-ink-2" else: "text-ink-3")])
          if unread:
            .span(class: "grid h-5 min-w-5 flex-none place-items-center rounded-full bg-accent px-1.5 text-[11.5px] font-semibold leading-none text-on-accent tabular-nums"):
              .text(r.unread.text())
              .span(" unread", class: "sr-only")

pub fn sidebar(s: State, class: str) -> ui.Node<Msg>:
  sec = display.sections(s.rows)
  loaded = s.rows_read_at > 0
  ui.nav(label: "Chats", class: ["flex min-h-0 flex-col bg-chrome", class]):
    .header(class: "flex h-14 flex-none items-center gap-2 px-5"):
      .h1("Chats", class: "text-[19px] font-semibold tracking-[-0.012em] text-ink")
      .span("Web preview", class: "rounded-full border border-line-4 px-2 py-0.5 text-[11px] font-medium text-ink-2")
    .div(class: "min-h-0 flex-1 overflow-y-auto overscroll-contain pb-4"):
      if not loaded and s.rows.isEmpty():
        if s.wire == .reconnecting or s.wire == .signed_out:
          .p("Your chats will show here once Note answers.", class: "px-5 py-6 text-[13.5px] text-ink-3")
        else:
          .add(skeletonRows())
      else:
        if sec.chats.isEmpty() and sec.agents.isEmpty():
          .p("No chats yet.", class: "px-5 py-6 text-[13.5px] text-ink-3")
        if not sec.chats.isEmpty():
          .ul(class: "flex flex-col gap-px px-2"):
            for r in sec.chats: .add(row(r, r.id == s.selected))
        if not sec.agents.isEmpty():
          .section(aria_labelledby: "agents-heading", class: "mt-4"):
            .h2("Agents", id: "agents-heading", class: "px-5 pb-1 text-[12px] font-semibold tracking-[0.02em] text-ink-3")
            .ul(class: "flex flex-col gap-px px-2"):
              for r in sec.agents: .add(row(r, r.id == s.selected))
        if sec.archived > 0:
          .p(class: "px-5 pt-4 text-[12px] text-ink-3"):
            .text(f'${sec.archived} archived ${if sec.archived == 1: "chat" else: "chats"} · in ')
            .a("classic Note", href: "/?archived=1", class: "text-accent-text underline decoration-1 underline-offset-2")
```

The composer, written as a view in this library's style:

```lsc
pub fn composer(d: Draft) -> ui.Node<Msg>:
  busy = d.text.trim() == "" or d.state == .sending
  ui.form(on_submit: Send(), class: "flex flex-none flex-wrap items-end gap-2 border-t border-line bg-card px-3 py-2 sm:px-5"):
    .textarea~
      value: d.text
      on_input: Typed()
      keys: [ui.press("Enter", Send())]
      rows: 1
      label: "Message"
      placeholder: "Message"
      aria_describedby: if d.state == .failed: "composer-error" else: null
      class: "max-h-40 min-h-10 flex-1 resize-none rounded-[20px] border border-line-4 bg-paper px-4 py-2 text-[15px] leading-5 text-ink outline-none focus-visible:ring-2 focus-visible:ring-focus"
    .button(
      submit: true
      disabled: busy
      label: "Send"
      class: ["press grid h-10 w-10 flex-none place-items-center rounded-full bg-accent text-on-accent outline-none focus-visible:ring-2 focus-visible:ring-focus", if busy: "opacity-50"]
    ):
      .add(icons.arrowUp(18))
    if d.state == .failed:
      .p(id: "composer-error", role: .alert, class: "basis-full text-[13px] text-alert"):
        .text("Not sent. ")
        .button("Retry", on_click: Retry(), class: "underline")

// What the TSX handlers do, as arms of the app's update.
fn composerUpdate(m: Model, e: ui.Event<Msg>) -> Step:
  if e.msg:
    | is Typed: Step(model: Model(...m, draft: Draft(...m.draft, text: e.value)), effects: [])
    | is Send:
      if m.draft.text.trim() == "" or m.draft.state == .sending: return Step(model: m, effects: [])
      sendDraft(m)
    | is Retry: sendDraft(m)
    | else: Step(model: m, effects: [])
```
