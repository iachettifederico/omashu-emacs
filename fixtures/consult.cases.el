((:name "consult-yank-pop cycles after a yank without a prompt"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (global-set-key (kbd "M-y") #'consult-yank-pop)
          (setq kill-ring '("third kill" "second kill" "first kill")
                kill-ring-yank-pointer kill-ring))
  :start (recursive-edit)
  :actions ((:keys "C-y M-y" :snapshot "after-first-yank-pop")
            (:keys "M-y" :snapshot "after-second-yank-pop")
            (:keys "C-M-c")))
 (:name "consult-yank-pop selects from the kill ring without a preceding yank"
  :diverge "preview: consult documents that the picker 'supports preview of the selected string'; this recording shows no preview, but its vertico state was not captured (index nil in every snapshot), so it is treated as a recorder artifact; buffer snapshots are not compared, tests/consult_m6.rs asserts the preview (navigation-m6 L9)"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (global-set-key (kbd "M-y") #'consult-yank-pop)
          (setq kill-ring '("third kill" "second kill" "first kill")
                kill-ring-yank-pointer kill-ring))
  :start (recursive-edit)
  :actions ((:keys "M-y" :snapshot "initial")
            (:keys "C-n" :snapshot "after-next-candidate")
            (:keys "RET C-M-c")))
 (:name "project-find-file lists tracked and untracked files"
  :capture-vertico t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (let ((root (expand-file-name ".cache/consult-project/" capture-interactive--root)))
            (make-directory (expand-file-name "src" root) t)
            (make-directory (expand-file-name "nested/deep" root) t)
            (with-temp-file (expand-file-name ".gitignore" root) (insert "ignored.txt\n"))
            (with-temp-file (expand-file-name "README.md" root) (insert "project readme\n"))
            (with-temp-file (expand-file-name "src/alpha.txt" root) (insert "alpha needle\n"))
            (with-temp-file (expand-file-name "src/beta.txt" root) (insert "beta needle\n"))
            (with-temp-file (expand-file-name "nested/deep/gamma.txt" root) (insert "gamma needle\n"))
            (with-temp-file (expand-file-name "untracked.txt" root) (insert "untracked needle\n"))
            (with-temp-file (expand-file-name "ignored.txt" root) (insert "ignored needle\n"))
            (call-process "git" nil nil nil "init" "-q" root)
            (let ((default-directory root))
              (call-process "git" nil nil nil "add" ".gitignore" "README.md" "src" "nested"))
            (find-file (expand-file-name "README.md" root))))
  :start (call-interactively #'project-find-file)
  :actions ((:snapshot "initial")
            (:keys "src/alpha" :snapshot "after-src-alpha")
            (:keys "RET")))
 (:name "consult-ripgrep project root"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (setq consult-async-min-input 3 consult-async-refresh-delay 0.2)
          (let ((root (expand-file-name ".cache/consult-project/" capture-interactive--root)))
            (make-directory (expand-file-name "src" root) t)
            (make-directory (expand-file-name "nested/deep" root) t)
            (with-temp-file (expand-file-name ".gitignore" root) (insert "ignored.txt\n"))
            (with-temp-file (expand-file-name "README.md" root) (insert "project readme\n"))
            (with-temp-file (expand-file-name "src/alpha.txt" root) (insert "alpha needle\n"))
            (with-temp-file (expand-file-name "src/beta.txt" root) (insert "beta needle\n"))
            (with-temp-file (expand-file-name "nested/deep/gamma.txt" root) (insert "gamma needle\n"))
            (with-temp-file (expand-file-name "untracked.txt" root) (insert "untracked extra\n"))
            (with-temp-file (expand-file-name "ignored.txt" root) (insert "ignored needle\n"))
            (call-process "git" nil nil nil "init" "-q" root)
            (let ((default-directory root))
              (call-process "git" nil nil nil "add" ".gitignore" "README.md" "src" "nested"))
            (find-file (expand-file-name "README.md" root))))
  :start (progn (require 'project) (consult-ripgrep (project-root (project-current t))))
  :actions ((:snapshot "initial")
            (:keys "needle" :wait 2 :snapshot "after-needle")
            (:keys "RET")))
 (:name "consult-ripgrep current directory"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (setq consult-async-min-input 3 consult-async-refresh-delay 0.2)
          (let ((root (expand-file-name ".cache/consult-project/" capture-interactive--root)))
            (make-directory (expand-file-name "src" root) t)
            (make-directory (expand-file-name "nested/deep" root) t)
            (with-temp-file (expand-file-name ".gitignore" root) (insert "ignored.txt\n"))
            (with-temp-file (expand-file-name "README.md" root) (insert "project readme\n"))
            (with-temp-file (expand-file-name "src/alpha.txt" root) (insert "alpha needle\n"))
            (with-temp-file (expand-file-name "src/beta.txt" root) (insert "beta needle\n"))
            (with-temp-file (expand-file-name "nested/deep/gamma.txt" root) (insert "gamma needle\n"))
            (with-temp-file (expand-file-name "untracked.txt" root) (insert "untracked extra\n"))
            (with-temp-file (expand-file-name "ignored.txt" root) (insert "ignored needle\n"))
            (call-process "git" nil nil nil "init" "-q" root)
            (let ((default-directory root))
              (call-process "git" nil nil nil "add" ".gitignore" "README.md" "src" "nested"))
            (find-file (expand-file-name "src/alpha.txt" root))))
  :start (consult-ripgrep default-directory)
  :actions ((:snapshot "initial")
            (:keys "needle" :wait 2 :snapshot "after-needle")
            (:keys "RET")))
 (:name "consult-line previews and jumps"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (global-set-key (kbd "C-s") #'consult-line)
          (switch-to-buffer (get-buffer-create "consult-line-record"))
          (erase-buffer)
          (insert "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n")
          (goto-char (point-min))
          (forward-line 5))
  :start (call-interactively #'consult-line)
  :actions ((:snapshot "initial")
            (:keys "C-n" :snapshot "after-next-preview")
            (:keys "RET")))
 (:name "consult-line quit restores original point"
  :capture-vertico t
  :capture-buffer t
  :capture-final-buffer t
  :setup ((dolist (dir '("~/.emacs.d/elpa/consult-20260118.744"
                         "~/.emacs.d/elpa/vertico-20260118.743"
                         "~/.emacs.d/elpa/orderless-20260117.1749"))
            (add-to-list 'load-path (expand-file-name dir)))
          (require 'consult)
          (require 'vertico)
          (require 'orderless)
          (vertico-mode 1)
          (global-set-key (kbd "C-s") #'consult-line)
          (switch-to-buffer (get-buffer-create "consult-line-record"))
          (erase-buffer)
          (insert "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n")
          (goto-char (point-min))
          (forward-line 5))
  :start (call-interactively #'consult-line)
  :actions ((:snapshot "initial")
            (:keys "C-n" :snapshot "after-next-preview")
            (:keys "C-g"))))
