;;; record-save-place.el --- Record M12 S6 save-place from real Emacs -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-save-place.el

(require 'json)
(require 'dired)
(require 'saveplace)
;; dired-support configures dired-narrow's key, but this isolated recorder does
;; not exercise narrowing and HOME deliberately contains no ELPA packages.
(unless (locate-library "dired-narrow") (provide 'dired-narrow))
(load (expand-file-name "dired-support.el" (file-name-directory (or load-file-name buffer-file-name))))

(defconst save-place-record--home
  (or (getenv "HOME") (error "record-save-place.el requires an isolated HOME")))
(setq user-emacs-directory (file-name-as-directory (expand-file-name ".omashu-emacs" save-place-record--home)))
(make-directory user-emacs-directory t)
(setq save-place-file (expand-file-name "places" user-emacs-directory))
(defconst save-place-record--root
  (progn (make-directory ".cache" t)
         (make-temp-file (expand-file-name ".cache/omashu-emacs-save-place-" default-directory) t)))

(defun save-place-record--reset ()
  (setq save-place-alist nil save-place-loaded t)
  (save-place-mode 1))

(defun save-place-record--file (name contents)
  (let ((path (expand-file-name name save-place-record--root)))
    (make-directory (file-name-directory path) t)
    (with-temp-file path (insert contents))
    path))

(defun save-place-record--visit-move-kill (path position)
  (let ((buffer (find-file-noselect path)))
    (with-current-buffer buffer (goto-char position))
    (kill-buffer buffer)))

(defun save-place-record--visit-point (path)
  (let ((buffer (find-file-noselect path)))
    (prog1 (with-current-buffer buffer (point)) (kill-buffer buffer))))

(defun save-place-record--entry (path)
  (cdr (assoc (expand-file-name path) save-place-alist)))

(defun save-place-record--dired-file-at-point ()
  (dired-get-filename nil t))

(defun save-place-record--dired-entry (directory)
  ;; saveplace keys Dired directories with a trailing slash.
  (save-place-record--entry (file-name-as-directory directory)))

(defun save-place-record--normalize-dired (value)
  (when value
    (replace-regexp-in-string (regexp-quote dired-record-root) "<RUN>/fixture" value t t)))

(defun save-place-record--normalized-dired-entry (directory)
  (when-let* ((entry (save-place-record--dired-entry directory)))
    `((dired-filename . ,(save-place-record--normalize-dired (cdr (assq 'dired-filename entry)))))))

(defun save-place-record--dired-open (directory &optional omit)
  ;; Omit must be enabled from dired-mode-hook: save-place restores point through
  ;; dired-initial-position-hook, which runs while the listing is constructed.
  (let ((dired-mode-hook (if omit (cons #'dired-omit-mode dired-mode-hook) dired-mode-hook)))
    (dired-noselect directory)))

(defun save-place-record--dired-visit-kill (directory position)
  (let ((buffer (save-place-record--dired-open directory)))
    (with-current-buffer buffer
      (cond
       ((eq position 'header) (goto-char (point-min)))
       ((eq position 'dotdot) (fiachetti/dired-top))
       (position (dired-goto-file (expand-file-name position directory))))
      (kill-buffer buffer))))

(defun save-place-record--dired-point (directory &optional omit)
  (let ((buffer (save-place-record--dired-open directory omit)))
    (prog1 (with-current-buffer buffer (save-place-record--dired-file-at-point))
      (kill-buffer buffer))))

(defun save-place-record--fresh-dired-point (directory)
  (let ((output (generate-new-buffer " *save-place dired restart output*")))
    (unwind-protect
        (progn
          (unless (zerop (call-process "emacs" nil output nil "--batch" "-Q"
                                       "--eval" (format "(progn (require 'saveplace) (require 'dired) (setq user-emacs-directory %S save-place-file %S) (save-place-mode 1) (let ((buffer (dired-noselect %S))) (with-current-buffer buffer (princ (or (dired-get-filename nil t) \"<header>\")))))" user-emacs-directory save-place-file directory)))
            (error "fresh Emacs Dired restart recorder failed: %s" (with-current-buffer output (buffer-string))))
          (with-current-buffer output (buffer-string)))
      (kill-buffer output))))

(let ((results nil))
  (save-place-record--reset)
  (let ((path (save-place-record--file "kill.txt" "alpha\nbeta\ngamma\n")))
    (save-place-record--visit-move-kill path 9)
    (push `((name . "kill then revisit restores point")
            (limit . ,save-place-limit)
            (moved . 9)
            (stored . ,(save-place-record--entry path))
            (restored . ,(save-place-record--visit-point path))) results))

  (save-place-record--reset)
  (let ((path (save-place-record--file "restart.txt" "alpha\nbeta\ngamma\n")))
    (save-place-record--visit-move-kill path 9)
    (save-place-kill-emacs-hook)
    ;; Use a second Emacs process: it must load the file written by this session.
    (let ((output (generate-new-buffer " *save-place restart output*")))
      (unwind-protect
          (progn
            (unless (zerop (call-process "emacs" nil output nil "--batch" "-Q"
                                         "--eval" (format "(progn (require 'saveplace) (setq user-emacs-directory %S save-place-file %S) (save-place-mode 1) (find-file %S) (princ (point)))" user-emacs-directory save-place-file path)))
              (error "fresh Emacs restart recorder failed"))
            (push `((name . "restart restores point")
                    (moved . 9)
                    (places_exists . ,(file-exists-p save-place-file))
                    (restored . ,(string-to-number (with-current-buffer output (buffer-string)))) ) results))
        (kill-buffer output))))

  (save-place-record--reset)
  (let ((path (save-place-record--file "shortened.txt" "0123456789\n")))
    (save-place-record--visit-move-kill path 10)
    (with-temp-file path (insert "tiny\n"))
    (push `((name . "shortened file clamps saved point")
            (moved . 10)
            (stored . ,(save-place-record--entry path))
            (restored . ,(save-place-record--visit-point path))) results))

  (save-place-record--reset)
  (let ((path (save-place-record--file "start.txt" "alpha\n")))
    (save-place-record--visit-move-kill path 1)
    (push `((name . "buffer start is not stored")
            (moved . 1)
            (stored . ,(save-place-record--entry path))
            (restored . ,(save-place-record--visit-point path))) results))

  (save-place-record--reset)
  (let* ((path (save-place-record--file "renamed.txt" "alpha\nbeta\n"))
         (renamed (expand-file-name "renamed-away.txt" save-place-record--root)))
    (save-place-record--visit-move-kill path 7)
    (rename-file path renamed)
    (save-place-alist-to-file)
    (push `((name . "renamed and deleted files are forgotten on save")
            (moved . 7)
            (old_entry_after_rename . ,(save-place-record--entry path))
            (renamed_restored . ,(save-place-record--visit-point renamed))
            (old_entry_after_save . ,(save-place-record--entry path))) results))

  (save-place-record--reset)
  (let ((path (save-place-record--file "deleted.txt" "alpha\nbeta\n")))
    (save-place-record--visit-move-kill path 7)
    (delete-file path)
    (save-place-alist-to-file)
    (push `((name . "deleted file is forgotten on save")
            (moved . 7)
            (old_entry_after_save . ,(save-place-record--entry path))) results))

  (save-place-record--reset)
  (let ((buffer (get-buffer-create " *save-place non-file*")))
    (with-current-buffer buffer (erase-buffer) (insert "alpha\nbeta") (goto-char 7) (kill-buffer buffer))
    (push `((name . "non-file buffer is skipped")
            (moved . 7)
            (entries . ,(length save-place-alist))) results))

  ;; Dired records the selected filename, not a character position.  Use the
  ;; user's Dired setup so its ordering, omit behavior, and top/bottom remaps
  ;; are the same ones the editor ports.
  (dired-record-setup)
  (let ((directory dired-record-root))
    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory "beta.txt")
    (push `((name . "dired selected file restores on reopen")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results)

    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory "beta.txt")
    (save-place-kill-emacs-hook)
    (push `((name . "dired selected file restores after restart")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--fresh-dired-point directory)))) results)

    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory "beta.txt")
    (delete-file (expand-file-name "beta.txt" directory))
    (push `((name . "dired deleted selected file keeps initial point")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results)
    (with-temp-file (expand-file-name "beta.txt" directory) (insert "beta-beta\n"))

    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory ".dotfile")
    (push `((name . "dired omitted selected file keeps initial point")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory t)))) results)

    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory 'header)
    (push `((name . "dired header is not stored")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results)

    (save-place-record--reset)
    (save-place-record--dired-visit-kill directory 'dotdot)
    (push `((name . "dired dotdot restores")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results)

    (save-place-record--reset)
    (let ((buffer (save-place-record--dired-open directory)))
      (with-current-buffer buffer (fiachetti/dired-top) (kill-buffer buffer)))
    (push `((name . "dired top stores dotdot")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results)

    (save-place-record--reset)
    (let ((buffer (save-place-record--dired-open directory)))
      (with-current-buffer buffer (fiachetti/dired-bottom) (kill-buffer buffer)))
    (push `((name . "dired bottom stores last entry")
            (stored . ,(save-place-record--normalized-dired-entry directory))
            (restored . ,(save-place-record--normalize-dired (save-place-record--dired-point directory)))) results))

  (with-temp-file (expand-file-name "save-place.json" (file-name-directory (or load-file-name buffer-file-name)))
    (insert (json-encode (vconcat (nreverse results))) "\n")))
