;;; record-parent-directories.el --- Record M12 S3 through C-x C-f -*- lexical-binding: t; -*-
;; Usage: env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-parent-directories.el

(require 'cl-lib)
(require 'json)
(require 'seq)

(defconst parent-directories-record--root (make-temp-file "omashu-emacs-parent-directories-" t))
(defconst parent-directories-record--fixtures (file-name-directory (or load-file-name buffer-file-name)))
(load (expand-file-name "parent-directories-support.el" parent-directories-record--fixtures) nil nil t)

;; Record with repository-local Ivy, never the user's Vertico configuration.
(setq package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory))
(package-initialize)
(require 'ivy)
(ivy-mode 1)
(fset 'yes-or-no-p 'y-or-n-p)

(defun parent-directories-record--normalize (value root)
  (if (stringp value)
      (replace-regexp-in-string (regexp-quote (file-truename root)) "<ROOT>"
                                (replace-regexp-in-string (regexp-quote root) "<ROOT>" value t t) t t)
    value))

(defun parent-directories-record--tree (root)
  (sort (mapcar (lambda (path) (file-relative-name path root))
                (directory-files-recursively root "." t nil t))
        #'string<))

(defun parent-directories-record--snapshot (root)
  `((directories . ,(vconcat (seq-filter (lambda (path) (file-directory-p (expand-file-name path root)))
                                          (parent-directories-record--tree root))))
    (files . ,(vconcat (seq-remove (lambda (path) (file-directory-p (expand-file-name path root)))
                                    (parent-directories-record--tree root))))))

(defun parent-directories-record--visit (path)
  ;; Execute the ordinary C-x C-f command path while supplying its file-name answer.
  ;; Ivy is loaded above; this replacement only makes its terminal prompt deterministic.
  (cl-letf (((symbol-function 'read-file-name) (lambda (&rest _) path)))
    (execute-kbd-macro (kbd "C-x C-f"))))

(defun parent-directories-record--run (case index)
  (let* ((root (expand-file-name (format "%02d" index) parent-directories-record--root))
         (default-directory root)
         (path (expand-file-name (plist-get case :path) root))
         (messages nil) (error-text nil) (buffer-name nil) (visited-path nil))
    (make-directory root t)
    (dolist (directory (plist-get case :directories)) (make-directory (expand-file-name directory root) t))
    (dolist (file (plist-get case :files)) (with-temp-file (expand-file-name (car file) root) (insert (cdr file))))
    (let ((case-buffer (get-buffer-create (format " *parent-directory-%d*" index))))
      (unwind-protect
          (progn
            (switch-to-buffer case-buffer)
            (cl-letf (((symbol-function 'message) (lambda (format-string &rest args) (let ((text (apply #'format-message format-string args))) (push text messages) text))))
              (condition-case err (parent-directories-record--visit path) (error (setq error-text (error-message-string err)))))
            (setq buffer-name (buffer-name (current-buffer)))
            (setq visited-path (and buffer-file-name (parent-directories-record--normalize buffer-file-name root)))
            (let ((after-visit (parent-directories-record--snapshot root))
                  (echo-after-visit (parent-directories-record--normalize (or (current-message) "") root)))
              (unless error-text
                (condition-case err (execute-kbd-macro (kbd "C-x C-s")) (error (setq error-text (error-message-string err)))))
              `((name . ,(plist-get case :name))
                (buffer_name . ,buffer-name)
                (visited_path . ,visited-path)
                (echo_after_visit . ,echo-after-visit)
                (echo_after_save . ,(parent-directories-record--normalize (or (current-message) "") root))
                (messages . ,(vconcat (mapcar (lambda (message) (parent-directories-record--normalize message root)) (nreverse messages))))
                (error . ,(parent-directories-record--normalize error-text root))
                (after_visit . ,after-visit)
                (after_save . ,(parent-directories-record--snapshot root)))))
        (when (buffer-live-p case-buffer) (kill-buffer case-buffer))))))

(let* ((cases (with-temp-buffer (insert-file-contents (expand-file-name "parent-directories.cases.el" parent-directories-record--fixtures)) (read (current-buffer))))
       (results (cl-loop for case in cases for index from 1 collect (parent-directories-record--run case index)))
       (json-encoding-pretty-print t))
  (with-temp-file (expand-file-name "parent-directories.json" parent-directories-record--fixtures)
    (insert (json-encode (vconcat results)) "\n")))
