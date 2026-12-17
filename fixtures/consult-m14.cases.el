;; Recorded from the user's Consult/Vertico setup.  The recorder runs each form in
;; a fresh isolated HOME; all files below therefore live under capture-interactive--root.
((:name "consult-buffer lists buffers recent files and bookmarks with preview and quit"
  :capture-vertico t :capture-windows t :capture-buffer t :capture-final-buffer t
  :setup ((require 'package)
          (setq package-user-dir (getenv "EMACS_ORACLE_ELPA"))
          (package-initialize)
          (require 'consult) (require 'vertico) (require 'recentf) (require 'bookmark)
          (vertico-mode 1)
          (let ((root (expand-file-name ".cache/consult-m14/" capture-interactive--root)))
            (make-directory root t)
            (with-temp-file (expand-file-name "recent.txt" root) (insert "recent text\n"))
            (with-temp-file (expand-file-name "marked.txt" root) (insert "marked text\n"))
            (recentf-mode 1)
            (setq recentf-list (list (expand-file-name "recent.txt" root))
                  bookmark-alist `(("M14 mark" (filename . ,(expand-file-name "marked.txt" root)))))
            (switch-to-buffer (get-buffer-create "m14 alpha")) (erase-buffer) (insert "alpha buffer\n")
            (switch-to-buffer (get-buffer-create "m14 beta")) (erase-buffer) (insert "beta buffer\n")
            (switch-to-buffer "m14 alpha")))
  :start (call-interactively #'consult-buffer)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "after-next-preview") (:keys "C-g")))
 (:name "consult-buffer accepts selected buffer"
  :capture-vertico t :capture-windows t :capture-final-buffer t
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'consult) (require 'vertico) (vertico-mode 1)
          (switch-to-buffer (get-buffer-create "m14 alpha")) (erase-buffer) (insert "alpha buffer\n")
          (switch-to-buffer (get-buffer-create "m14 beta")) (erase-buffer) (insert "beta buffer\n")
          (switch-to-buffer "m14 alpha"))
  :start (call-interactively #'consult-buffer)
  :actions ((:keys "C-n" :snapshot "after-next-preview") (:keys "RET")))
 (:name "consult-buffer-other-window previews accepts and quits"
  :capture-vertico t :capture-windows t :capture-final-buffer t
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'consult) (require 'vertico) (vertico-mode 1)
          (switch-to-buffer (get-buffer-create "m14 alpha")) (erase-buffer) (insert "alpha buffer\n")
          (switch-to-buffer (get-buffer-create "m14 beta")) (erase-buffer) (insert "beta buffer\n")
          (switch-to-buffer "m14 alpha"))
  :start (call-interactively #'consult-buffer-other-window)
  :actions ((:snapshot "initial") (:keys "C-n" :snapshot "after-next-preview") (:keys "RET")))
 (:name "consult-find recursively lists project files previews accepts and quits"
  :capture-vertico t :capture-windows t :capture-buffer t :capture-final-buffer t
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'consult) (require 'vertico) (vertico-mode 1)
          (let ((root (expand-file-name ".cache/consult-m14-project/" capture-interactive--root)))
            (make-directory (expand-file-name "nested" root) t)
            (with-temp-file (expand-file-name "README.md" root) (insert "readme\n"))
            (with-temp-file (expand-file-name "nested/needle.rb" root) (insert "def needle\nend\n"))
            (call-process "git" nil nil nil "init" "-q" root)
            (find-file (expand-file-name "README.md" root))))
  :start (call-interactively #'consult-find)
  :actions ((:snapshot "initial") (:keys "needle" :wait 1 :snapshot "after-needle") (:keys "RET")))
 (:name "consult-ripgrep uses split filter and quit restores"
  :capture-vertico t :capture-windows t :capture-buffer t :capture-final-buffer t
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'consult) (require 'vertico) (vertico-mode 1)
          (let ((root (expand-file-name ".cache/consult-m14-project/" capture-interactive--root)))
            (make-directory root t) (with-temp-file (expand-file-name "search.txt" root) (insert "alpha needle\nbeta needle\n"))
            (call-process "git" nil nil nil "init" "-q" root) (find-file (expand-file-name "search.txt" root))))
  :start (call-interactively #'consult-ripgrep)
  :actions ((:snapshot "initial") (:keys "needle#beta" :wait 2 :snapshot "after-search") (:keys "C-g")))
 (:name "consult-imenu groups Ruby definitions previews accepts and quits"
  :capture-vertico t :capture-windows t :capture-buffer t :capture-final-buffer t
  :setup ((require 'package) (setq package-user-dir (getenv "EMACS_ORACLE_ELPA")) (package-initialize)
          (require 'consult) (require 'vertico) (vertico-mode 1)
          (let ((path (expand-file-name ".cache/consult-m14-symbols.rb" capture-interactive--root)))
            (with-temp-file path (insert "class M14Thing\n  def alpha\n  end\n\n  def beta\n  end\nend\n"))
            (find-file path) (goto-char (point-min))))
  :start (call-interactively #'consult-imenu)
  :actions ((:snapshot "initial") (:keys "C-n C-n" :snapshot "after-beta") (:keys "C-g"))))
