// Lays out a report. The words come from document.rs, and the colours from
// report.css. Text from the package arrives as data, so Typst never runs it.
#let report = json("report.json")

#let navy = rgb("#102037")
#let line-colour = rgb("#d9d6e6")
#let muted = rgb("#4a4a5f")
#let surface = rgb("#f5f4fa")
#let tones = (
  good: rgb("#1a6b3c"),
  caution: rgb("#855000"),
  bad: rgb("#a1262f"),
  neutral: muted,
)

#set document(title: report.title, date: none)
#set page(
  paper: "us-letter",
  margin: (x: 0.9in, top: 0.9in, bottom: 0.9in),
  footer: context [
    #set text(size: 8.5pt, fill: muted)
    #report.footer #h(1fr) Page #counter(page).display() of #counter(page).final().first()
  ],
)
#set text(font: "Noto Sans", size: 10pt, lang: "en", region: "US", fill: rgb("#17172a"), hyphenate: false)
#set par(leading: 0.65em)
#set list(marker: none, indent: 0pt, body-indent: 0pt, spacing: 0.9em)

// Lets a long path or identifier wrap, which has no spaces to wrap at. An empty
// space allows that without adding a character to text that a reader copies.
#let wrap(value) = {
  show regex("[^\s]{24,}"): word => {
    for part in word.text.matches(regex("[^/._\-]{1,24}[/._\-]*|[/._\-]+")) [#part.text#h(0pt)]
  }
  value
}

// The word carries the meaning. The shape and colour only repeat it.
#let badge(mark) = {
  let colour = tones.at(mark.tone)
  let shape = if mark.tone == "good" { circle(radius: 0.28em, fill: colour) } else if mark.tone == "caution" {
    polygon(fill: colour, (0em, 0.6em), (0.35em, 0em), (0.7em, 0.6em))
  } else if mark.tone == "bad" { square(size: 0.55em, fill: colour) } else {
    circle(radius: 0.25em, stroke: 0.09em + colour)
  }
  box[#pdf.artifact(box(shape))#h(0.35em)#text(fill: colour, weight: "bold", mark.word)]
}

#show figure.caption: it => align(left, text(fill: muted, it.body))
#show heading.where(level: 1): set text(size: 19pt)
#show heading.where(level: 2): it => {
  set text(size: 14pt)
  block(above: 1.8em, below: 0.9em, width: 100%, stroke: (bottom: 1.5pt + rgb("#8a2bad")), inset: (bottom: 0.4em), it.body)
}
#show heading.where(level: 3): set text(size: 11pt)
#show heading.where(level: 3): set block(above: 1.6em, below: 0.8em)

#let checklist(items) = list(..items.map(item => {
  badge(item.mark)
  h(0.5em)
  wrap(item.text)
  if item.detail != none {
    linebreak()
    text(size: 9pt, fill: muted, wrap(item.detail))
  }
  if item.items.len() > 0 {
    block(inset: (left: 0.9em, y: 0.2em), above: 0.8em, stroke: (left: 1.5pt + line-colour), checklist(item.items))
  }
}))

#let facts(rows) = table(
  columns: (auto, 1fr),
  stroke: (rest: none, bottom: 0.5pt + line-colour),
  inset: (left: 0pt, right: 1.5em, y: 0.5em),
  ..rows.map(((name, value)) => (pdf.header-cell(scope: "row", text(fill: muted, name)), wrap(value))).flatten(),
)

#let results(block-of) = figure(
  kind: table,
  supplement: none,
  numbering: none,
  caption: figure.caption(position: top, block-of.caption),
  table(
    columns: (1.6fr, ..block-of.columns.slice(1).map(_ => 1fr)),
    align: left,
    stroke: (rest: none, bottom: 0.5pt + line-colour),
    fill: (_, y) => if y == 0 { surface },
    table.header(..block-of.columns.map(column => strong(wrap(column)))),
    ..block-of
      .rows
      .map(((name, marks)) => (
        pdf.header-cell(scope: "row", wrap(name)),
        ..marks.map(mark => if mark == none [Not run] else { badge(mark) }),
      ))
      .flatten(),
  ),
)

#pdf.artifact(block(width: 100%, fill: navy, inset: 10pt, below: 1.6em, stroke: (bottom: 2pt + rgb("#e482ff")), {
  set text(fill: white, weight: "bold")
  grid(columns: 2, column-gutter: 8pt, align: horizon, image("logo.svg", height: 20pt), [OpenStage Track])
}))

#heading(level: 1, wrap(report.title))

#block(width: 100%, fill: surface, inset: 10pt, stroke: (left: 4pt + tones.at(report.outcome.tone)))[
  #par[#text(size: 12pt, badge(report.outcome)) #h(0.5em) #report.summary]
]

#for block-of in report.blocks {
  if block-of.kind == "heading" {
    heading(level: block-of.level, {
      wrap(block-of.text)
      if block-of.mark != none { h(0.7em) + badge(block-of.mark) }
    })
  } else if block-of.kind == "paragraph" {
    par(wrap(block-of.text))
  } else if block-of.kind == "facts" {
    facts(block-of.rows)
  } else if block-of.kind == "checklist" {
    checklist(block-of.items)
  } else if block-of.kind == "table" {
    results(block-of)
  }
}
