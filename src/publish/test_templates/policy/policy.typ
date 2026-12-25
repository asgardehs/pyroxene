// A made-up template that only the tests use. It has what `report` doesn't: no example document,
// page functions that aren't the entry, two images of its own, and only some of the callouts.

#let policy-ink = rgb("#22313F")
#let policy-line = rgb("#8395A7")

// Its title and date have no names, so it can't be the entry function.
#let policy-cover(title, issued, logo) = {
  set page(fill: policy-ink)
  set text(fill: white)
  image(logo, width: 2cm)
  strong(title)
  parbreak()
  issued
}

// Sets up a page and takes one thing, so it could be the entry function.
#let policy-divider(title, logo: "assets/logo-dark.svg") = {
  set page(fill: policy-ink)
  image(logo, width: 2cm)
  text(fill: white, title)
}

#let policy-table(columns: auto, ..cells) = table(columns: columns, stroke: policy-line, ..cells)
#let policy-th(body) = strong(body)

#let policy-callout(kind: "Notice", body) = block(stroke: (left: 2pt + policy-line), inset: 6pt)[*#kind* \ #body]
#let policy-notice(body) = policy-callout(body)
#let policy-caution(body) = policy-callout(kind: "Caution", body)
#let policy-warning(body) = policy-callout(kind: "Warning", body)
#let policy-danger(body) = policy-callout(kind: "Danger", body)

#let policy(
  title: "Untitled policy",
  version: "XX",
  doc-type: "Policy",
  owner: "Nobody yet",
  issued: "Month DD, YYYY",
  author: none,
  cover: true,
  toc: true,
  logo-light: "assets/logo-light.svg",
  logo-dark: "assets/logo-dark.svg",
  body,
) = {
  // `author` is used as text here, so it can't be content
  set document(title: title, author: if author == none { () } else { author })
  if cover { policy-cover(title, issued, logo-dark) }
  set page(
    paper: "a4",
    header: image(logo-light, height: 0.5cm),
    footer: [#doc-type #version, #owner],
  )
  if toc { outline() }
  body
}
