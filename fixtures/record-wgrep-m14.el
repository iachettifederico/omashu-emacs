;;; record-wgrep-m14.el --- Record M14 wgrep oracle -*- lexical-binding: t; -*-
(require 'json)
(require 'package)
(require 'grep)

(defvar record-wgrep-m14--root nil)
(defvar record-wgrep-m14--output nil)
(defvar record-wgrep-m14--project nil)
(defvar record-wgrep-m14--messages nil)
(defvar record-wgrep-m14--writes nil)
(defvar record-wgrep-m14--snapshots nil)
(defvar record-wgrep-m14--prefix-error nil)
(defvar record-wgrep-m14--outcome "recorded")
(defvar record-wgrep-m14--error nil)

(defun record-wgrep-m14--normalize (value)
  (cond
   ((stringp value)
    (let ((value (replace-regexp-in-string
                  (regexp-quote record-wgrep-m14--root) "<RUN>" value t t)))
      (replace-regexp-in-string (regexp-quote (getenv "HOME")) "<HOME>" value t t)))
   ((consp value)
    (cons (record-wgrep-m14--normalize (car value))
          (record-wgrep-m14--normalize (cdr value))))
   ((vectorp value) (vconcat (mapcar #'record-wgrep-m14--normalize value)))
   (t value)))

(defun record-wgrep-m14--message (original format-string &rest args)
  (let ((text (apply #'format-message format-string args)))
    (push text record-wgrep-m14--messages)
    (apply original format-string args)))

(defun record-wgrep-m14--write-region (original start end filename &rest args)
  (when (stringp filename)
    (push filename record-wgrep-m14--writes))
  (apply original start end filename args))

(defun record-wgrep-m14--json-bool (value)
  (if value t :json-false))

(defun record-wgrep-m14--files ()
  (vconcat
   (mapcar
    (lambda (name)
      `((name . ,name)
        (contents . ,(with-temp-buffer
                       (insert-file-contents (expand-file-name name record-wgrep-m14--project))
                       (buffer-string)))))
    '("alpha.txt" "beta.txt"))))

(defun record-wgrep-m14--file-buffers ()
  (vconcat
   (mapcar
    (lambda (name)
      (let ((file (expand-file-name name record-wgrep-m14--project))
            (buffer (get-file-buffer (expand-file-name name record-wgrep-m14--project))))
        `((name . ,name)
          (visited . ,(record-wgrep-m14--json-bool buffer))
          (modified . ,(record-wgrep-m14--json-bool
                        (and buffer (buffer-modified-p buffer))))
          (saved . ,(record-wgrep-m14--json-bool
                     (and buffer (not (buffer-modified-p buffer)))))
          (saved_to_disk . ,(record-wgrep-m14--json-bool
                             (member file record-wgrep-m14--writes))))))
    '("alpha.txt" "beta.txt"))))

(defun record-wgrep-m14--buffer ()
  `((name . ,(buffer-name))
    (mode . ,(symbol-name major-mode))
    (point . ,(point))
    (text . ,(buffer-substring-no-properties (point-min) (point-max)))))

(defun record-wgrep-m14--probe (position)
  (save-excursion
    (goto-char position)
    `((position . ,position)
      (character . ,(string (char-after)))
      (read_only . ,(not (null (get-text-property position 'read-only))))
      (insert_error . ,(condition-case err
                           (progn (insert "X") (delete-char -1) nil)
                         (error (error-message-string err)))))))

(defun record-wgrep-m14--editability ()
  (save-excursion
    (goto-char (point-min))
    (re-search-forward "^alpha.txt:1:")
    (let ((prefix (match-beginning 0))
          (text (match-end 0)))
      `((prefix . ,(record-wgrep-m14--probe prefix))
        (match_text . ,(record-wgrep-m14--probe text))))))

(defun record-wgrep-m14--snapshot (label &optional editability)
  (let ((snapshot `((label . ,label)
                    (message . ,(current-message))
                    (messages . ,(vconcat (nreverse record-wgrep-m14--messages)))
                    (buffer . ,(record-wgrep-m14--buffer))
                    (files . ,(record-wgrep-m14--files))
                    (file_buffers . ,(record-wgrep-m14--file-buffers)))))
    (when editability
      (setq snapshot
            (append snapshot `((editability . ,(record-wgrep-m14--editability))))))
    (push snapshot record-wgrep-m14--snapshots))
  (setq record-wgrep-m14--messages nil
        record-wgrep-m14--writes nil))

(defun record-wgrep-m14--make-project ()
  (setq record-wgrep-m14--project
        (expand-file-name "grep-project" record-wgrep-m14--root))
  (make-directory record-wgrep-m14--project t)
  (with-temp-file (expand-file-name "alpha.txt" record-wgrep-m14--project)
    (insert "alpha needle\nalpha spare\n"))
  (with-temp-file (expand-file-name "beta.txt" record-wgrep-m14--project)
    (insert "beta needle\nbeta spare\n")))

(defun record-wgrep-m14--prepare-embark-header ()
  "Make the two-line Embark export header read-only for wgrep."
  (let ((inhibit-read-only t)
        (wgrep-inhibit-modification-hook t))
    (goto-char (point-min))
    (let ((start (point-min)))
      (forward-line 2)
      (put-text-property start (point) 'read-only t)
      (put-text-property start (point) 'wgrep-header t))))

(defun record-wgrep-m14--make-grep-buffer ()
  (let ((default-directory record-wgrep-m14--project))
    (switch-to-buffer (get-buffer-create "*Embark Export: nil - #needle*"))
    (erase-buffer)
    ;; This is the exact text shape from embark-m14.json case 5.
    (insert "Exported grep results:\n\nbeta.txt:1:beta needle\nalpha.txt:1:alpha needle\n")
    (grep-mode)
    (setq-local default-directory record-wgrep-m14--project)
    (setq-local wgrep-header&footer-parser #'record-wgrep-m14--prepare-embark-header)
    (goto-char (point-min))))

(defun record-wgrep-m14--replace-result (file line old new)
  (goto-char (point-min))
  (unless (search-forward (format "%s:%s:" file line) nil t)
    (error "Could not find %s:%s" file line))
  (unless (search-forward old (line-end-position) t)
    (error "Could not find result text %s" old))
  (replace-match new t t))

(defun record-wgrep-m14--enter-wgrep ()
  (wgrep-change-to-wgrep-mode))

(defun record-wgrep-m14--finish ()
  (wgrep-finish-edit))

(defun record-wgrep-m14--abort ()
  (wgrep-abort-changes))

(defun record-wgrep-m14--mark-deletion ()
  (goto-char (point-min))
  (unless (search-forward "beta.txt:1:beta needle" nil t)
    (error "Could not find beta result"))
  (beginning-of-line)
  (wgrep-mark-deletion))

(defun record-wgrep-m14--case-editability ()
  (record-wgrep-m14--make-grep-buffer)
  (record-wgrep-m14--snapshot "initial-grep-buffer")
  (record-wgrep-m14--enter-wgrep)
  (record-wgrep-m14--snapshot "after-wgrep-change-to-wgrep-mode" t))

(defun record-wgrep-m14--case-finish ()
  (record-wgrep-m14--make-grep-buffer)
  (record-wgrep-m14--enter-wgrep)
  (record-wgrep-m14--replace-result "alpha.txt" 1 "alpha needle" "alpha changed")
  (record-wgrep-m14--replace-result "beta.txt" 1 "beta needle" "beta changed")
  (record-wgrep-m14--snapshot "after-two-edits" t)
  (record-wgrep-m14--finish)
  (record-wgrep-m14--snapshot "after-wgrep-finish-edit"))

(defun record-wgrep-m14--case-abort ()
  (record-wgrep-m14--make-grep-buffer)
  (record-wgrep-m14--enter-wgrep)
  (record-wgrep-m14--replace-result "alpha.txt" 1 "alpha needle" "alpha changed")
  (record-wgrep-m14--snapshot "after-edit-before-abort" t)
  (record-wgrep-m14--abort)
  (record-wgrep-m14--snapshot "after-wgrep-abort-changes"))

(defun record-wgrep-m14--case-deletion ()
  (record-wgrep-m14--make-grep-buffer)
  (record-wgrep-m14--enter-wgrep)
  (let ((binding (lookup-key wgrep-mode-map (kbd "C-c C-d"))))
    (record-wgrep-m14--snapshot "after-wgrep-change-to-wgrep-mode")
    (if (eq binding #'wgrep-mark-deletion)
        (progn
          (record-wgrep-m14--mark-deletion)
          (record-wgrep-m14--snapshot "after-wgrep-mark-deletion" t)
          (record-wgrep-m14--finish)
          (record-wgrep-m14--snapshot "after-finish-deletion"))
      (record-wgrep-m14--snapshot "wgrep-delete-not-bound"))))

(defun record-wgrep-m14--case-prefix-read-only ()
  (record-wgrep-m14--make-grep-buffer)
  (record-wgrep-m14--enter-wgrep)
  (goto-char (point-min))
  (re-search-forward "^alpha.txt:1:")
  (goto-char (match-beginning 0))
  (setq record-wgrep-m14--prefix-error
        (condition-case err
            (progn (insert "BROKEN") nil)
          (error (error-message-string err))))
  (record-wgrep-m14--snapshot "after-prefix-edit-attempt" t))

(defconst record-wgrep-m14--cases
  '(("editability" . record-wgrep-m14--case-editability)
    ("finish" . record-wgrep-m14--case-finish)
    ("abort" . record-wgrep-m14--case-abort)
    ("deletion" . record-wgrep-m14--case-deletion)
    ("prefix-read-only" . record-wgrep-m14--case-prefix-read-only)))

(defun record-wgrep-m14-main (output index)
  (setq record-wgrep-m14--root default-directory
        record-wgrep-m14--output output
        record-wgrep-m14--messages nil
        record-wgrep-m14--writes nil
        record-wgrep-m14--snapshots nil
        record-wgrep-m14--prefix-error nil
        record-wgrep-m14--outcome "recorded"
        record-wgrep-m14--error nil)
  (setq package-user-dir (getenv "EMACS_ORACLE_ELPA"))
  (package-initialize)
  (require 'wgrep)
  (setq wgrep-auto-save-buffer t)
  (record-wgrep-m14--make-project)
  (let ((case (nth index record-wgrep-m14--cases)))
    (advice-add 'message :around #'record-wgrep-m14--message)
    (advice-add 'write-region :around #'record-wgrep-m14--write-region)
    (unwind-protect
        (condition-case err
            (funcall (cdr case))
          (error
           (setq record-wgrep-m14--outcome "error"
                 record-wgrep-m14--error (error-message-string err))
           (record-wgrep-m14--snapshot
            (format "error: %s" record-wgrep-m14--error))))
      (advice-remove 'message #'record-wgrep-m14--message)
      (advice-remove 'write-region #'record-wgrep-m14--write-region))
    (with-temp-file record-wgrep-m14--output
      (insert (json-encode
               (vector
                (record-wgrep-m14--normalize
                 `((name . ,(car case))
                   (outcome . ,record-wgrep-m14--outcome)
                   (error . ,record-wgrep-m14--error)
                   (prefix_insert_error . ,record-wgrep-m14--prefix-error)
                   (snapshots . ,(vconcat (nreverse record-wgrep-m14--snapshots)))))))
              "\n"))))
