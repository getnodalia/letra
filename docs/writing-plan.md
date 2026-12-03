# Writing plan: beyond a Word clone

> **Status:** active · P1 shipped in 0.4.0 (sources, library, import/export, manager) · **Started:** 2026-11-25 · Tracks the work that makes Letra better than Word
> at long, cited, scientific writing. Parity with Word is tracked in [`gaps.md`](gaps.md); this
> page is the other half: what Letra does that Word does not.

## Who this is for

Someone writing a final-year project (TFG/TFM), a thesis, a paper, a book or a school textbook
who has never typeset anything and still wants the result to look professionally laid out. Word
makes that person fight the tool (a source manager from 2007, equations that need a ribbon,
chapter numbering that breaks). LaTeX gives the result but not the experience. Letra should give
the LaTeX result with the Word experience, and keep `.docx` as the file so supervisors and
publishers can still open it.

## Principles

1. **Everything stays a real `.docx`.** New features write fields, styles, bookmarks and
   sources that Word also reads; nothing needs a Letra-only format. Where Word has no
   equivalent, the feature degrades to plain, correct text.
2. **Everything is a command.** Each feature is a command with a schema, so the ribbon, the
   command line, the control channel and MCP all reach it, and agents can write a thesis too.
3. **Offline first.** Nothing leaves the machine unless the person asks (a DOI lookup is a button,
   never a background request).
4. **Beautiful by default.** Templates and styles ship with good typography (measure, leading,
   hanging indents, italics where the style guide wants them) so the first page already looks
   right. Same Nodalia Design look as the rest of the suite: no gradients, no glows.
5. **Spanish and English from day one.** Every string is translated; every template exists in
   both languages.

## Baseline (0.3.0)

Already there: Word's source manager (per document), 12 citation styles from a fixed table,
`CITATION`/`BIBLIOGRAPHY` fields, Zotero over its desktop protocol, footnotes and endnotes,
captions with `SEQ` fields and cross-references, tables of contents and figures, an equation
editor with Unicode-math and LaTeX input and equation numbers, and 13 templates (18 with the thesis, the papers, the book and the textbook).

What is missing, and why it hurts a writer:

| Gap | Effect |
| --- | --- |
| Sources live inside one document | The same 40 references are retyped for every chapter or paper |
| No BibTeX, RIS or CSL-JSON import | Anyone with a Zotero, Mendeley, Google Scholar or journal export starts from zero |
| Entries are plain text, no italics, DOI ignored | Journal and book titles are not italic and DOIs are lost, so a bibliography is wrong in APA, Vancouver and IEEE |
| No Vancouver, AMA, Nature, ACS | Health, medicine and science students have no style for their field |
| No theorem/definition/proof blocks | Maths, physics and engineering text is typed by hand and renumbered by hand |
| Equation numbers do not follow chapters, no list of equations | `(2.3)` style numbering and a list of equations need manual work |
| No thesis, paper, book or textbook templates (now in File › New) | The first hour goes into styles, page numbers, front matter and chapter openers |

## Increments

Priority order; each ships as its own pull request with tests, screenshots and release notes.

### P1. Sources and citations (0.4.0)

- **Import** BibTeX (`.bib`), RIS, CSL-JSON and Word's `Sources.xml`, from a file or pasted text,
  with accents, braces, months, page ranges and name forms handled; duplicates are matched by DOI
  or by title, author and year.
- **Export** the document's sources as BibTeX, RIS or CSL-JSON, so they move to Zotero or LaTeX.
- **My library**: a personal list of sources kept in the settings folder, shared by every
  document. A document uses a copy of the sources it cites (as Word does), so files stay
  self-contained.
- **Source Manager** redesign: search, two lists (this document, my library), a live preview of
  the formatted entry and the in-text citation in the current style, a style picker, paste
  to import, and one-click add to the other list.
- **Styles**: Vancouver, ACM and Harvard (Cite Them Right) are in (15 styles); DOI, issue, edition and
  editor in every template that uses them; italic titles where the style guide asks for them. AMA,
  Nature and ACS need superscript numbering and come later.
- Later: DOI and ISBN lookup (explicit button), CSL style file import, citation ranges
  (`[1–3]`), superscript numbering, notes-and-bibliography styles, cite-while-you-write search box.

### P2. Scientific writing (0.5.0)

- Numbered equations that follow the chapter (`(2.3)`), with a list of equations. **Done**:
  References › Equations › Number Equation (`references.numberEquation`) centres the equation on its
  line and puts `(chapter.SEQ)` at the right margin; the paragraph is Caption-based, so
  cross-references and a table of figures of the label `Equation` list them.
- Theorem, lemma, proposition, corollary, definition, example, remark and proof blocks: styled,
  numbered by chapter or by document, cross-referenceable, listed on demand. **Done**: References ›
  Theorems › Insert Theorem (`references.theorem`). A block is a Caption-based paragraph, so Insert
  Cross-reference lists it under its label and a table of figures of that label is a list of
  theorems.
- Figure and table captions with chapter-aware numbers, subfigures.
- Units and symbols: a quick list, siunitx-style spacing between number and unit.
- Abbreviation and symbol lists generated from the text.

### P3. Document types and templates (0.5.0)

- **Thesis / TFG** (done, in File › New): cover, title page, declaration, abstract in two languages, acknowledgements,
  contents, lists of figures, tables and abbreviations, numbered chapters, bibliography,
  appendices, with roman front-matter numbering and arabic body numbering.
- **Scientific paper** (done, two entries in File › New): a general journal layout in one column
  (sections 1, 1.1) and an IEEE-like one with the title across the page and the body in two
  columns (sections I., A.), each with abstract, keywords, a figure, a table, a numbered equation,
  citations and the references they make.
- **Book** (done): half-title, title page, copyright page, dedication, contents and preface in
  roman numerals, parts and chapters that open on a right-hand page, mirrored margins, running
  heads that differ on left and right pages, drop caps on chapter openers, acknowledgements, an
  index made from marked words, and a colophon. The trim size is a trade 6×9 in (A5 in Spanish).
- **School textbook** (done): units that open with what the student will learn, lessons with
  worked-example, remember and summary boxes, a numbered equation and table, exercises numbered
  from 1 in each unit, a glossary and the answers. Margin notes are not there yet: they need
  floating side text that follows the page, so the boxes carry that material for now.

### P4. Typography and export quality

- Hyphenation, justification and ligature checks; widow and orphan control on by default in the
  long-document templates; optical margin hints.
- PDF export with outline, tagged structure, embedded fonts and correct page labels for front
  matter.

### P5. Academic mode: LaTeX's result without LaTeX (done, 0.8.0)

Three commands, one pane (References › Academic) and a button to polish, for a document that
already exists, whoever made it:

- `academic.format` sets the whole document in a style guide's look in one step: **Classic thesis**
  (Times 12 at 1.5, justified, 3 cm at the binding), **APA 7** (double spaced, indented
  paragraphs, APA citations), **IEEE paper** (Times 10, narrow margins, IEEE citations) or
  **Modern report** (Cambria and Calibri). It writes the page margins and the styles (body,
  headings, title, caption, notes), so every paragraph follows and a later edit of a style still
  works; headings can be numbered 1, 1.1, 1.1.1 in the same step.
- `academic.polish` fixes what LaTeX does silently: the language's quotation marks, ellipses,
  double and trailing spaces, spaces before punctuation, dashes, page ranges and no-break spaces
  before units and after labels. One undo step, idempotent, and code, hidden text and tracked
  deletions are left alone.
- `academic.check` finds what a supervisor, a reviewer or a LaTeX compile would catch: citations
  without a source, broken cross-references, headings that skip a level or say nothing, figures
  and tables the text never mentions, sources never cited, a bibliography never inserted, template
  text left in place, paragraphs that run on, and the document properties. Each finding is a jump
  and, where there is one, a fix.

Not done: citation ranges (`[1–3]`), an abbreviations list and a list of equations button.

## How each increment is checked

- Unit tests next to the code, a failing test before each fix, command-level tests that go
  through the same entry points the ribbon uses.
- A DOCX save and reopen test for everything written to the file.
- Screenshots from the running app, light and dark, attached to the pull request.
- Spanish strings added in the same pull request (the interface audit fails otherwise).
