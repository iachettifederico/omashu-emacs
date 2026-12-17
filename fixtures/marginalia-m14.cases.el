((:name "M-x commands show docstrings and bindings"
  :capture-vertico t
  :snapshot-data record-marginalia-m14-snapshot
  :normalize (lambda (value) (replace-regexp-in-string (regexp-quote capture-interactive--root) "<RUN>" value))
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'vertico) (require 'orderless) (require 'marginalia)
          (vertico-mode 1) (marginalia-mode 1)
          (setq completion-styles '(orderless basic)))
  :start (execute-extended-command nil)
  :actions ((:keys "forward-char" :snapshot "commands") (:keys "C-g")))
 (:name "find-file shows file modes size and modification time"
  :capture-vertico t
  :snapshot-data record-marginalia-m14-snapshot
  :normalize (lambda (value) (replace-regexp-in-string (regexp-quote capture-interactive--root) "<RUN>" value))
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'vertico) (require 'marginalia)
          (vertico-mode 1) (marginalia-mode 1)
          (let ((root (expand-file-name ".cache/marginalia-m14/" capture-interactive--root)))
            (make-directory root t)
            (with-temp-file (expand-file-name "annotated.txt" root) (insert "marginalia\n"))
            (set-file-modes (expand-file-name "annotated.txt" root) #o644)
            (set-file-times (expand-file-name "annotated.txt" root) (encode-time 0 0 12 2 1 2020))
            (setq default-directory root)))
  :start (call-interactively #'find-file)
  :actions ((:snapshot "files") (:keys "C-g")))
 (:name "consult-buffer shows buffer size mode and file path"
  :capture-vertico t
  :snapshot-data record-marginalia-m14-snapshot
  :normalize (lambda (value) (replace-regexp-in-string (regexp-quote capture-interactive--root) "<RUN>" value))
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'vertico) (require 'consult) (require 'marginalia)
          (vertico-mode 1) (marginalia-mode 1)
          (let ((path (expand-file-name ".cache/marginalia-m14/buffer.rb" capture-interactive--root)))
            (make-directory (file-name-directory path) t)
            (with-temp-file path (insert "class MarginaliaM14\nend\n"))
            (find-file path) (ruby-mode)
            (switch-to-buffer (get-buffer-create "m14 plain")) (erase-buffer) (insert "plain\n")
            (switch-to-buffer "buffer.rb")))
  :start (consult-buffer)
  :actions ((:snapshot "buffers") (:keys "C-g"))))
