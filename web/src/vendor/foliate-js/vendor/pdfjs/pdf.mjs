// Not part of foliate-js. foliate's own PDF adapter (`pdf.js`) imports this file, but moreader
// reads PDFs with `pdfjs-dist` from npm (see src/lib/reader/pdf.ts) and never opens a PDF
// through foliate. The empty file only keeps the bundler happy; `update.sh` recreates it.
export {};
