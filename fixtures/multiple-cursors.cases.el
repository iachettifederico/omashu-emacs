;;; Recorded multiple-cursors command-loop cases.  F5..F9 are data mappings in the recorder.
((:name "mark-next edit and commands"
  :before "◆one▮ one one one"
  :actions ("<f5>" "<f5>" "<f5>" "X" "DEL" "C-d" "C-f" "C-b" "C-a" "C-e" "M-f" "M-b" "C-k" "C-w" "M-w" "C-y" "C-/"))
 (:name "mark previous and skip next"
  :before "one one one ◆one▮"
  :actions ("<f6>" "<f7>"))
 (:name "mark next without region adds line cursor"
  :before "first\n▮second\nthird"
  :actions ("<f5>"))
 (:name "mark all like selected"
  :before "▮foo◆ foo foo"
  :actions ("<f8>"))
 (:name "edit lines unequal lengths"
  :before "ab▮c\na\nabcdef◆"
  :actions ("<f9>" "Z"))
 (:name "quit first deactivates regions then exits"
  :before "▮one◆ one"
  :actions ("<f5>" "C-g" "C-g"))
 (:name "return exits cursors"
  :before "▮one◆ one"
  :actions ("<f5>" "RET"))
 (:name "run once mark next leaves existing cursors"
  :before "▮one◆ one one"
  :actions ("<f5>" "<f5>"))
 (:name "duplicate positions are removed"
  :before "▮one◆ one"
  :actions ("<f5>" "C-a"))
 (:name "non ascii matches and edit"
  :before "café ▮café◆ café"
  :actions ("<f5>" "é"))
 (:name "no more matches message"
  :before "▮one◆"
  :actions ("<f5>"))
 (:name "forward delete mirrors"
  :before "▮one◆ one"
  :actions ("<f5>" "C-d"))
 (:name "word movement mirrors"
  :before "▮one◆ two one two"
  :actions ("<f5>" "M-f" "M-b"))
 (:name "kills and cursor-local yanks"
  :before "▮one◆ one"
  :actions ("<f5>" "C-k" "C-y"))
 (:name "kill region copy then cursor-local yank"
  :before "▮one◆ one"
  :setup ((setq mc/cmds-to-run-for-all '(kill-region)))
  :actions ("<f5>" "C-w" "M-w" "C-y"))
 (:name "undo multi cursor edit"
  :before "▮one◆ one"
  :actions ("<f5>" "X" "C-/"))
 (:name "mark next skips selected region"
  :before "▮one◆ one one"
  :actions ("<f5>"))
 (:name "mark all exact matches"
  :before "▮foo◆ foo food foo"
  :actions ("<f8>"))
 (:name "newline exits cursors"
  :before "▮one◆ one"
  :actions ("<f5>" "RET"))
 (:name "duplicate cursors after same movement"
  :before "▮one◆ one"
  :actions ("<f5>" "C-a" "C-a"))
 (:name "non ascii surrounding match"
  :before "é▮café◆ écafé écafé"
  :actions ("<f5>" "X"))
 (:name "gui return exits cursors"
  :before "▮one◆ one"
  :actions ("<f5>" "<return>")))
