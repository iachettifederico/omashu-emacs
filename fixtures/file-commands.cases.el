;;; file-commands.cases.el --- M12 S2 real-Emacs file command cases -*- lexical-binding: t; -*-

((:name "delete confirmed"
  :command fiachetti/delete-file-and-buffer :answer "y" :file "delete.txt")
 (:name "delete declined"
  :command fiachetti/delete-file-and-buffer :answer "n" :file "keep.txt")
 (:name "delete non-file buffer"
  :command fiachetti/delete-file-and-buffer :answer "y")
 (:name "rename untracked file"
  :command fiachetti/rename-current-file :rename-to "untracked-renamed.txt" :file "untracked.txt")
 (:name "rename git tracked file"
  :command fiachetti/rename-current-file :rename-to "tracked-renamed.txt" :file "tracked.txt" :git tracked)
 (:name "rename into another directory"
  :command fiachetti/rename-current-file :rename-to "other/moved.txt" :file "source.txt" :directories ("other"))
 (:name "rename refuses existing destination"
  :command fiachetti/rename-current-file :rename-to "existing.txt" :file "source.txt" :existing "existing.txt")
 (:name "copy full path from file buffer"
  :command fiachetti/copy-file-path :file "path.txt")
 (:name "copy full path from non-file buffer"
  :command fiachetti/copy-file-path :default-directory "working")
 (:name "copy file name from file buffer"
  :command fiachetti/copy-file-name :file "name.txt")
 (:name "copy file name from non-file buffer"
  :command fiachetti/copy-file-name :default-directory "working")
 (:name "chmod relative user execute"
  :command fiachetti/change-file-mode :answer "u+x" :file "mode-u-x.txt" :mode #o644)
 (:name "chmod absolute numeric"
  :diverge "User L4: octal modes set the mode directly"
  :command fiachetti/change-file-mode :answer "644" :file "mode-644.txt" :mode #o600)
 (:name "chmod relative group other remove write"
  :command fiachetti/change-file-mode :answer "go-w" :file "mode-go-w.txt" :mode #o666))
