// Markdown is supplied as JSON, never interpreted as Typst markup.
#let doc = json("document.json")
#let t = doc.theme
#let settings = doc.settings
#let report = settings.report
#let title(body) = if report { upper(body) } else { body }
#let color(c) = rgb(..c)
#let accent = color(t.accent)
#let ink = color(t.ink)
#let rule = color(t.line)
#let sans = ("DejaVu Sans", "Libertinus Serif")
#let face = if t.serif { ("Libertinus Serif", "DejaVu Sans") } else { sans }
#let size = t.size * 0.65pt
#let field(value) = context {
  let index = counter(page)
  let s = value.replace("{page}", str(index.get().first())).replace("{pages}", str(index.final().first()))
  for (i, part) in s.split("\n").enumerate() {
    if i > 0 { linebreak() }
    if report and part.contains(": ") {
      let label = part.split(": ").first() + ": "
      text(weight: "bold", label)
      text(part.slice(label.len()))
    } else {
      text(weight: if i == 0 and not report { "bold" } else { "regular" }, part)
    }
  }
}
#let band(fields, sides, logo: none) = {
  set text(font: sans, size: 8pt, fill: ink)
  set par(leading: 3.4pt)
  let cell(i, fallback) = {
    let side = sides.at(i)
    let pos = if side == none { fallback } else { (left: left, center: center, right: right).at(side) }
    align(pos, field(fields.at(i)))
  }
  let logo-image = if logo != none { image(logo, width: 25mm, height: 11mm, fit: "contain") }
  let first = cell(0, left)
  if fields.len() == 3 and fields.at(1) != "" {
    grid(columns: (1fr, 1fr, 1fr), column-gutter: 3mm, align: horizon,
      first, cell(1, center), cell(2, right))
  } else if report and fields.len() == 2 {
    // An auto-sized column has no spare space to align a short single line.
    let width = if fields.first() == "" { 0pt } else if fields.last() == "" { 1fr }
      else if sides.first() == none { auto } else { 1fr }
    grid(columns: (width, if fields.last() == "" and fields.first() != "" { 0pt } else { 2fr }, auto), column-gutter: 6mm, align: horizon,
      first, cell(1, left), logo-image)
  } else {
    let width = if fields.last() == "" { 0pt } else if sides.last() == none and fields.first() != "" { auto } else { 1fr }
    grid(columns: (auto, if fields.first() == "" { 0pt } else { 1fr }, width),
      column-gutter: if logo == none { 0pt } else { 4mm }, align: horizon,
      logo-image, first, cell(-1, right))
  }
}
#set document(title: doc.title)
#set page(paper: "a4", fill: color(t.paper),
  margin: (x: 20mm, top: 31mm, bottom: 24mm),
  header-ascent: 5mm, footer-descent: 5mm,
  header: if doc.logo != none or settings.header != ("", "") {
    block(width: 100%, stroke: (bottom: 0.65pt + if report { ink } else { accent }), inset: (bottom: 2.8mm),
      band(settings.header, settings.header_align, logo: doc.logo))
  },
  footer: if settings.footer != ("", "", "") {
    block(width: 100%, stroke: (top: 0.6pt + rule), inset: (top: 2.5mm), band(settings.footer, settings.footer_align))
  })
#set text(font: face, size: size, fill: ink, hyphenate: false)
#set par(leading: (t.leading - 0.95) * 0.8em, spacing: t.spacing * 0.55pt)
#show link: set text(fill: accent)
#show heading: it => {
  let sizes = if report { (1.72, 1.38, 1.16, 1.04, 0.97, 0.92) } else { (2.05, 1.53, 1.26, 1.1, 1, 0.95) }
  let scale = sizes.at(it.level - 1)
  let before = if it.level <= 2 { 1.6em } else if report { 1.35em } else { 1em }
  block(above: before, below: if report { 0.88em } else { 0.65em }, sticky: true, {
    set text(size: scale * t.at("heading_scale") * size, weight: "bold",
      tracking: if report { 0.025em } else { 0pt },
      fill: if not report and (it.level == 2 or it.level == 4) { accent } else { ink })
    set par(leading: 0.42em)
    title(it.body)
  })
}
#let inline(runs) = {
  if runs.len() > 0 { metadata(runs.first().row) }
  for (i, r) in runs.enumerate() {
    if r.start > 0 and (i == 0 or runs.at(i - 1).image != none) { metadata(-4 - r.start) }
    let v = if r.image != none {
      if r.math { box(baseline: 18%, image(r.image, height: 1.3em)) }
      else { image(r.image, width: 100%, height: 35mm, fit: "contain") }
    } else if r.code { raw(r.text) } else { r.text }
    if r.bold { v = strong(v) }
    if r.em { v = emph(v) }
    if r.strike { v = strike(v) }
    if r.link != none { v = link(r.link, v) }
    v
  }
  if runs.len() > 0 { metadata(-1) }
}
// Measure the available column beside a picture and split only at word boundaries.
// Each fragment retains its original link and emphasis.
#let picture(b, runs) = layout(area => {
  let p = b.at("placement", default: (width: 0, side: "center"))
  let side = (left: left, center: center, right: right).at(p.side)
  let width = if p.width == 0 { area.width } else { area.width * p.width / 100 }
  let full = image(b.path, width: width)
  let img = if measure(full).height > 220mm { image(b.path, height: 220mm) } else { full }
  if runs == none { return align(side, img) }
  let size = measure(img)
  let gap = 4mm
  let col = area.width - size.width - gap
  let pieces = runs.map(r => r.text.matches(regex("\S+\s*|\s+")).map(m => (..r, text: m.text, start: r.start + r.text.slice(0, m.start).codepoints().len()))).flatten()
  let paragraph(parts) = par(justify: report, inline(parts))
  let lo = 0
  let hi = pieces.len()
  while lo < hi {
    let n = calc.ceil((lo+hi)/2)
    if measure(block(width: col, paragraph(pieces.slice(0,n)))).height <= size.height + 5pt {
      lo = n
    } else { hi = n - 1 }
  }
  let beside = paragraph(pieces.slice(0,lo))
  if side == left {
    grid(columns: (size.width, 1fr), column-gutter: gap, img, beside)
  } else {
    grid(columns: (1fr, size.width), column-gutter: gap, beside, img)
  }
  if lo < pieces.len() { paragraph(pieces.slice(lo)) }
})
#let consumed = false
#let toc = doc.blocks.position(b => b.kind == "toc")
#let cover = settings.cover and doc.blocks.any(b => b.kind == "break")
#for (i,b) in doc.blocks.enumerate() {
  if consumed { consumed = false; continue }
  if b.kind == "heading" {
    if cover {
      if b.level == 1 {
        v(4mm)
        block(width: 94%, text(size: if report { 25pt } else { 30pt }, weight: "bold", title(inline(b.runs))))
        v(1mm)
      } else {
        block(above: 4mm, below: 3mm, text(size: if report { 13pt } else { 15pt }, fill: if report { ink } else { accent }, weight: "bold", title(inline(b.runs))))
      }
    } else {
      let prefix = if b.number == "" { "" } else { b.number + " " }
      heading(level: b.level, outlined: toc == none or i > toc, prefix + inline(b.runs))
    }
  } else if b.kind == "break" {
    cover = false
    pagebreak(weak: true)
  } else if b.kind == "toc" {
    set text(size: 10pt)
    set par(leading: 0.44em, spacing: 0.55em)
    show outline.entry.where(level: 2): set text(weight: "bold", fill: if report { ink } else { accent })
    metadata(-2)
    outline(title: none, depth: 3, indent: 0.85em)
    metadata(-3)
  } else if b.kind == "table" {
    let cells = b.cells.map(inline)
    set text(size: 0.88em)
    set par(leading: 0.47em)
    let widths = if b.cols == 2 and b.cells.at(1).any(r => r.text != "") { (34%, 66%) }
      else if b.cols == 3 { (28%, 30%, 42%) }
      else if b.cols == 4 and cover { (17%, 20%, 39%, 24%) }
      else { (1fr,) * b.cols }
    let skip = if b.header { b.cols } else { 0 }
    let head = if b.header {
      (table.header(..cells.slice(0,b.cols).map(c => text(weight: "bold", fill: if report { ink } else { accent }, c))),)
    } else { () }
    if cover { v(4mm) }
    table(columns: widths, inset: (x: 6pt, y: if cover { 7pt } else { 4.5pt }),
      stroke: (x, y) => (bottom: 0.45pt + rule),
      fill: (x, y) => if b.header and y == 0 { color(t.quote) } else if calc.even(y + if b.header { 0 } else { 1 }) { color(t.code) },
      ..head,
      ..cells.slice(skip).enumerate().map(((i, c)) => {
        let length = b.cells.at(i + skip).map(r => r.text.len()).sum(default: 0)
        table.cell(breakable: length > 500, c)
      }))
  } else if b.kind == "space" {
    metadata(b.row); metadata(-1)
    v(1em)
  } else if b.kind == "rule" {
    line(length: 100%, stroke: 0.65pt + rule)
  } else if b.kind == "code" {
    block(width: 100%, fill: color(t.code), inset: 9pt, radius: 3pt,
      raw(b.text, lang: b.lang, block: true))
  } else if b.kind == "image" {
    let following = doc.blocks.at(i+1, default: none)
    consumed = b.at("placement", default: (:)).at("wrap", default: false) and following != none and following.kind == "body" and not following.quote and following.prefix == "" and following.runs.all(r => r.image == none)
    picture(b, if consumed { following.runs } else { none })
  } else if b.kind == "math" {
    align(center, image(b.path))
  } else if b.kind == "remote" {
    text(b.text + " (" + b.url + ")")
  } else {
    let body = inline(b.runs)
    if cover and i == 0 {
      v(14mm)
      line(length: 17mm, stroke: 3pt + accent)
      v(3mm)
      body = text(size: 10pt, tracking: 1pt, weight: "bold", fill: if report { ink } else { accent }, upper(body))
    } else if cover {
      v(4mm)
    }
    if b.prefix != "" {
      body = pad(left: calc.max(0, b.indent - 1) * 1.3em, grid(columns: (auto, 1fr), column-gutter: 0.6em,
        text(fill: accent, weight: "bold", b.prefix), body))
    }
    if b.quote {
      block(width: 100%, inset: 8pt, stroke: (left: 2pt + accent), fill: color(t.quote), body)
    } else if report and not cover and b.prefix == "" {
      par(spacing: 1.05em, justify: true, body)
    } else { body }
  }
  parbreak()
}
