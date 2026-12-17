;;; dired-support.el --- Shared oracle setup for dired milestone 7 -*- lexical-binding: t; -*-

;; The fixture lives inside its own parent so `^` lists a directory this file controls (dired-m7 L5).
(defconst dired-record-root (expand-file-name ".cache/dired-parent/fixture" default-directory))

(defun dired-record-write (name contents &optional executable)
  (let ((path (expand-file-name name dired-record-root)))
    (make-directory (file-name-directory path) t)
    (with-temp-file path (insert contents))
    (when executable (set-file-modes path #o755))))

(defun dired-record-set-times (path)
  (set-file-times path (encode-time 4 4 3 2 1 2026)))

(defun dired-record-make-tree ()
  (make-directory dired-record-root t)
  (dolist (directory '("alpha-dir" "beta-dir" "empty-dir"))
    (make-directory (expand-file-name directory dired-record-root) t))
  (dired-record-write "alpha-dir/inside.txt" "inside\n")
  (dired-record-write "alpha.txt" "alpha\n")
  (dired-record-write "beta.txt" "beta-beta\n")
  (dired-record-write ".dotfile" "dot\n")
  (dired-record-write ".#lock" "lock\n")
  (dired-record-write "#autosave#" "autosave\n")
  (dired-record-write "foo~" "backup\n")
  (dired-record-write "run.sh" "#!/bin/sh\necho run\n" t)
  (make-symbolic-link "alpha.txt" (expand-file-name "alpha-link" dired-record-root) t)
  (dolist (path (directory-files-recursively dired-record-root "." t))
    (dired-record-set-times path))
  (dired-record-set-times dired-record-root)
  (dired-record-set-times (file-name-directory (directory-file-name dired-record-root))))

(defun dired-record-normalize (value)
  (when value
    (let* ((text (format "%s" value))
           (parent (directory-file-name
                    (file-name-directory (directory-file-name dired-record-root))))
           (short-root (abbreviate-file-name dired-record-root))
           (short-parent (abbreviate-file-name parent)))
      ;; Prompts abbreviate paths below $HOME while dired headers use absolute
      ;; paths; normalize both before the generic home-path replacement.
      (setq text (replace-regexp-in-string (regexp-quote dired-record-root) "<RUN>/fixture" text t t))
      (setq text (replace-regexp-in-string (regexp-quote short-root) "<RUN>/fixture" text t t))
      ;; The parent that `^` lists (the fixture replacement above is longer).
      (setq text (replace-regexp-in-string (regexp-quote parent) "<RUN>" text t t))
      (setq text (replace-regexp-in-string (regexp-quote short-parent) "<RUN>" text t t))
      (setq text (replace-regexp-in-string "/home/[^[:space:]\\\"’]+" "<HOME>" text))
      ;; Files created during a case carry today's date in ls's recent format ("Mon DD HH:MM");
      ;; match any day so recordings do not change from one day to the next (dired-m7 L5).
      (setq text (replace-regexp-in-string
                  "\\(Jan\\|Feb\\|Mar\\|Apr\\|May\\|Jun\\|Jul\\|Aug\\|Sep\\|Oct\\|Nov\\|Dec\\) [ 0-9][0-9] [0-9][0-9]:[0-9][0-9]"
                  "Jan  2  2026" text))
      ;; Normalize only the owner/group columns in an ls -l entry.  Anchoring
      ;; at dired's two-character mark column and the mode/link-count fields
      ;; leaves file names and symlink ` -> target' text untouched.
      (setq text (replace-regexp-in-string
                  "^\\(. \\)\\([-dlcbps][rwxSTst-]\\{9\\}[.+@]?\\)[ \\t]+\\([0-9]+\\)[ \\t]+[^ \\t\\n]+[ \\t]+[^ \\t\\n]+"
                  "\\1\\2 \\3 user group" text))
      text)))

(defun dired-record-setup ()
  ;; Match the user's global init: every yes-or-no prompt accepts a single key.
  (fset 'yes-or-no-p 'y-or-n-p)
  (require 'package)
  (setq package-user-dir (expand-file-name "~/.emacs.d/elpa"))
  (package-initialize)
  (add-to-list 'load-path (expand-file-name "dired-hacks-utils-20240629.1906" package-user-dir))
  (add-to-list 'load-path (expand-file-name "dired-narrow-20250511.2303" package-user-dir))
  (require 'dired)
  (require 'dired-x)
  (require 'dired-narrow)
  (setq dired-listing-switches "-aBhl --group-directories-first"
        dired-omit-files "^\\.?#\\|^\\.$\\|^\\.[^\\.]"
        dired-omit-verbose nil)
  (add-hook 'dired-mode-hook #'dired-hide-details-mode)
  (put 'dired-find-alternate-file 'disabled nil)
  (defun fiachetti/dired-top () (interactive) (goto-char (point-min)) (dired-next-line 2))
  (defun fiachetti/dired-bottom () (interactive) (goto-char (point-max)) (dired-next-line -1))
  (define-key dired-mode-map [remap beginning-of-buffer] #'fiachetti/dired-top)
  (define-key dired-mode-map [remap end-of-buffer] #'fiachetti/dired-bottom)
  (define-key dired-mode-map (kbd "/") #'dired-narrow)
  (dired-record-make-tree))

(defun dired-record-open (&optional omit)
  ;; S5: omit mode on by default in EVERY dired buffer, so enable it from the mode hook
  ;; (buffers opened by RET, ^ or a get it too); each case runs in a fresh Emacs.
  (when omit (add-hook (quote dired-mode-hook) (function dired-omit-mode)))
  (dired dired-record-root)
  (setq capture-interactive--target-buffer (current-buffer))
  (recursive-edit))

(defun dired-record-open-at-file (&optional omit)
  (when omit (add-hook (quote dired-mode-hook) (function dired-omit-mode)))
  (dired dired-record-root)
  (setq capture-interactive--target-buffer (current-buffer))
  (dired-record-goto "alpha.txt")
  (recursive-edit))

(defun dired-record-goto (name)
  (interactive)
  (dired-goto-file (expand-file-name name dired-record-root)))

(defun dired-record-goto-directory () (interactive) (dired-record-goto "alpha-dir"))
(defun dired-record-goto-file () (interactive) (dired-record-goto "alpha.txt"))
(defun dired-record-create-refresh-file ()
  (interactive) (dired-record-write "fresh.txt" "fresh\n") (dired-record-set-times (expand-file-name "fresh.txt" dired-record-root)))
(defun dired-record-tree ()
  (interactive)
  (setq capture-interactive--result
        (mapconcat #'file-relative-name (sort (directory-files-recursively dired-record-root "." t) #'string<) "\n")))

(provide 'dired-support)
