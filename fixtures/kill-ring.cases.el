((:name "kill region"
  :before "one ◆two▮ three"
  :keys "C-w")
 (:name "copy region leaves buffer unchanged"
  :before "one ◆two▮ three"
  :keys "M-w")
 (:name "kill line from middle"
  :before "one\ntw▮o\nthree"
  :keys "C-k")
 (:name "kill line at end joins next line"
  :before "one▮\ntwo"
  :keys "C-k")
 (:name "kill line on empty line"
  :before "one\n▮\ntwo"
  :keys "C-k")
 (:name "kill line at end of buffer errors"
  :before "one\nlast▮"
  :keys "C-k")
 (:name "yank after kill"
  :before "one\n▮two"
  :setup ((kill-new "inserted"))
  :keys "C-y")
 (:name "consecutive kill line appends to one kill entry"
  :before "one▮\ntwo\nthree"
  :setup ((kill-line 1) (setq last-command 'kill-region))
  :keys "C-k")
 (:name "delete selection typing replaces region"
  :before "one ◆two▮ three"
  :setup ((delete-selection-mode 1))
  :command (lambda () (interactive)
             (let ((this-command 'self-insert-command)
                   (last-command-event ?X))
               (delete-selection-pre-hook)
               (self-insert-command 1))))
 (:name "delete selection DEL removes region"
  :before "one ◆two▮ three"
  :setup ((delete-selection-mode 1))
  :keys "DEL"))
