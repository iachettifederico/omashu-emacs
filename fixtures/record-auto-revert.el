;;; record-auto-revert.el --- Record M12 S5 auto-revert from real Emacs -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-auto-revert.el

(require 'json)
(require 'cl-lib)

(defconst auto-revert-record--home (or (getenv "HOME") (error "record-auto-revert.el requires isolated HOME")))
(defconst auto-revert-record--data (expand-file-name ".omashu-emacs" auto-revert-record--home))
(setq user-emacs-directory (file-name-as-directory auto-revert-record--data))
(make-directory user-emacs-directory t)
(defconst auto-revert-record--root
  (progn (make-directory ".cache" t)
         (make-temp-file (expand-file-name ".cache/omashu-emacs-auto-revert-" default-directory) t)))

(defun auto-revert-record--normalize (value)
  (replace-regexp-in-string (regexp-quote auto-revert-record--root) "<ROOT>" value t t))

(defun auto-revert-record--state (buffer)
  (with-current-buffer buffer
    `((contents . ,(buffer-string))
      (point . ,(point))
      (mark . ,(mark t))
      (mark_active . ,(region-active-p))
      (window_start . ,(window-start (get-buffer-window buffer)))
      (modified . ,(buffer-modified-p))
      (visited_file_exists . ,(file-exists-p buffer-file-name)))))

(defun auto-revert-record--write (file contents)
  (with-temp-file file (insert contents))
  ;; File systems with coarse mtimes still need a visible metadata change.
  (set-file-times file (time-add (current-time) 2)))

(defun auto-revert-record--case (name function)
  (let ((messages nil) result)
    (cl-letf (((symbol-function 'message)
               (lambda (format-string &rest args)
                 (let ((text (apply #'format-message format-string args)))
                   (push text messages) text))))
      (setq result (funcall function)))
    `((name . ,name) (messages . ,(vconcat (mapcar #'auto-revert-record--normalize (nreverse messages))))
      (result . ,result))))

(defun auto-revert-record--f5 (answer)
  (let (prompt)
    (cl-letf (((symbol-function 'y-or-n-p)
               (lambda (value) (setq prompt value) answer)))
      (call-interactively (key-binding (kbd "<f5>"))))
    `((prompt . ,prompt) (answer . ,answer))))

(setq auto-revert-interval 5)
(global-auto-revert-mode 1)
(global-set-key (kbd "<f5>") 'revert-buffer)
(fset 'yes-or-no-p 'y-or-n-p)

(let ((results
       (list
        (auto-revert-record--case "unmodified file change"
          (lambda ()
            (let* ((file (expand-file-name "unmodified.txt" auto-revert-record--root))
                   (buffer (progn (auto-revert-record--write file "one\ntwo\nthree\n") (find-file-noselect file))))
              (switch-to-buffer buffer) (goto-char 6) (push-mark 2 t t) (set-window-start (selected-window) 5)
              (auto-revert-record--write file "ONE\ntwo\nthree\nfour\n")
              (with-current-buffer buffer (auto-revert-handler))
              (prog1 (auto-revert-record--state buffer) (kill-buffer buffer)))))
        (auto-revert-record--case "modified file change"
          (lambda ()
            (let* ((file (expand-file-name "modified.txt" auto-revert-record--root))
                   (buffer (progn (auto-revert-record--write file "one\ntwo\n") (find-file-noselect file))))
              (switch-to-buffer buffer) (with-current-buffer buffer (goto-char 2) (insert "X"))
              (auto-revert-record--write file "ONE\ntwo\n")
              (with-current-buffer buffer (auto-revert-handler))
              (prog1 (auto-revert-record--state buffer) (kill-buffer buffer)))))
        (auto-revert-record--case "deleted file"
          (lambda ()
            (let* ((file (expand-file-name "deleted.txt" auto-revert-record--root))
                   (buffer (progn (auto-revert-record--write file "one\n") (find-file-noselect file))))
              (switch-to-buffer buffer) (delete-file file)
              (with-current-buffer buffer (auto-revert-handler))
              (prog1 (auto-revert-record--state buffer) (kill-buffer buffer)))))
        (auto-revert-record--case "f5 unmodified"
          (lambda ()
            (let* ((file (expand-file-name "f5-unmodified.txt" auto-revert-record--root))
                   (buffer (progn (auto-revert-record--write file "one\ntwo\n") (find-file-noselect file))))
              (switch-to-buffer buffer) (goto-char 5) (auto-revert-record--write file "ONE\ntwo\n")
              (let ((answer (auto-revert-record--f5 t)))
                (prog1 `((state . ,(auto-revert-record--state buffer)) (answers . ,(vector answer)))
                  (kill-buffer buffer))))))
        (auto-revert-record--case "f5 modified answers"
          (lambda ()
            (let* ((file (expand-file-name "f5-modified.txt" auto-revert-record--root))
                   (buffer (progn (auto-revert-record--write file "one\ntwo\n") (find-file-noselect file))))
              (switch-to-buffer buffer) (with-current-buffer buffer (goto-char 2) (insert "X"))
              (auto-revert-record--write file "ONE\ntwo\n")
              (let ((answers (vector (auto-revert-record--f5 nil) (auto-revert-record--f5 t))))
                (prog1 `((state . ,(auto-revert-record--state buffer)) (answers . ,answers))
                  (kill-buffer buffer)))))))))
  (with-temp-file (expand-file-name "auto-revert.json" (file-name-directory (or load-file-name buffer-file-name)))
    (insert (auto-revert-record--normalize (json-encode (vconcat results))) "\n")))
