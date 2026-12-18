;;; record-sudo-edit.el --- Record S12 sudo-edit naming without privilege -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) devenv shell -- emacs --batch -Q -l fixtures/record-sudo-edit.el
;; This recorder never invokes sudo: `find-alternate-file' is advised before
;; `sudo-edit' can hand the TRAMP name to file I/O.

(require 'json)
(defconst sudo-edit-record--home (or (getenv "HOME") (error "requires isolated HOME")))
(setq user-emacs-directory (file-name-as-directory (expand-file-name ".omashu-emacs" sudo-edit-record--home)))
(load (or (getenv "SUDO_EDIT_SOURCE") (error "SUDO_EDIT_SOURCE must name sudo-edit.el")) nil nil t)

(let* ((root (make-temp-file "sudo-edit-record-" t))
       (file (expand-file-name "protected.conf" root))
       (target nil)
       (messages nil))
  (with-temp-file file (insert "original\n"))
  (find-file file)
  (cl-letf (((symbol-function 'find-alternate-file)
             (lambda (name)
               ;; Do not resolve or access NAME: it is a TRAMP /sudo:: name.
               (setq target name)
               (set-visited-file-name name t t)))
            ((symbol-function 'message)
             (lambda (format-string &rest args)
               (let ((text (apply #'format-message format-string args)))
                 (push text messages)
                 text))))
    (sudo-edit))
  (let ((normalize (lambda (value) (replace-regexp-in-string (regexp-quote root) "<ROOT>" value t t))))
    (let ((result `((buffer_name . ,(buffer-name))
                    (file_name . ,(funcall normalize buffer-file-name))
                    (tramp_target . ,(funcall normalize target))
                    (mode_line . ,(format-mode-line mode-line-format))
                    (prompt . nil)
                    (messages . ,(vconcat (nreverse messages))))))
      (with-temp-file (expand-file-name "sudo-edit.json" (file-name-directory (or load-file-name buffer-file-name)))
        (insert (json-encode result) "\n")))))
