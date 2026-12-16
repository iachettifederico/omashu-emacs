;;; record-word-wrap.el --- S9 recorder note -*- lexical-binding: t; -*-
;;
;; S9 must be recorded through fixtures/record-word-wrap.sh, which delegates to
;; the shared terminal command-loop recorder.  A scripted GUI frame does not
;; synchronize redisplay with injected C-n/C-p and is not a valid visual-motion
;; oracle.  The terminal fixture records at W+1 columns: its final column draws
;; the continuation `\\`, while the GUI indicates continuation in the fringe
;; without consuming a text column.  The glyph is display-only, never buffer text.
