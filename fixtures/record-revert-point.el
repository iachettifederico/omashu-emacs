;;; record-revert-point.el --- Record Emacs revert point placement -*- lexical-binding: t; -*-
;; Usage: HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-revert-point.el

(require 'json)
(require 'cl-lib)
(require 'autorevert)

(defconst revert-point-record--home
  (or (getenv "HOME") (error "record-revert-point.el requires an isolated HOME")))
(defconst revert-point-record--data (expand-file-name ".omashu-emacs" revert-point-record--home))
(setq user-emacs-directory (file-name-as-directory revert-point-record--data))
(make-directory user-emacs-directory t)
(defconst revert-point-record--root (make-temp-file "omashu-emacs-revert-point-" t))

(defun revert-point-record--position (text needle offset)
  "Return the one-based position OFFSET characters into NEEDLE in TEXT."
  (let ((match (string-match (regexp-quote needle) text)))
    (unless match (error "Needle %S not found" needle))
    (+ 1 match offset)))

(defun revert-point-record--state (buffer)
  (with-current-buffer buffer
    `((text . ,(buffer-string))
      (point . ,(point))
      (mark . ,(mark t))
      (mark_active . ,(and (region-active-p) t))
      (modified . ,(and (buffer-modified-p) t)))))

(defun revert-point-record--prepare (file old point-needle point-offset mark-needle mark-offset mark-active)
  (with-temp-file file (insert old))
  (let ((buffer (find-file-noselect file)))
    (with-current-buffer buffer
      (goto-char (revert-point-record--position old point-needle point-offset))
      (when mark-needle
        (set-mark (revert-point-record--position old mark-needle mark-offset))
        (if mark-active (activate-mark) (deactivate-mark))))
    buffer))

(defun revert-point-record--run (method file old new point-needle point-offset mark-needle mark-offset mark-active case-fold)
  (let ((case-fold-search case-fold)
        (buffer (revert-point-record--prepare file old point-needle point-offset mark-needle mark-offset mark-active)))
    (unwind-protect
        (progn
          (unless (eq method 'replace-buffer-contents)
            (with-temp-file file (insert new)))
          ;; Call the requested primitive directly without its unrelated
          ;; supersession prompt (revert-buffer itself handles that prompt).
          (when (eq method 'insert-file-contents)
            (with-current-buffer buffer (set-visited-file-modtime)))
          (pcase method
            ('revert (with-current-buffer buffer (revert-buffer t t t)))
            ('auto-revert
             (let ((global-auto-revert-mode t))
               (with-current-buffer buffer
                 (setq auto-revert-mode t)
                 (auto-revert-handler))))
            ('replace-buffer-contents
             (let ((source (generate-new-buffer " *revert-point-source*")))
               (unwind-protect
                   (with-current-buffer source (insert new))
                 (with-current-buffer buffer (replace-buffer-contents source))
                 (kill-buffer source))))
            ('insert-file-contents
             (with-current-buffer buffer (insert-file-contents file nil nil nil t))))
          (revert-point-record--state buffer))
      (when (buffer-live-p buffer) (kill-buffer buffer)))))

(defun revert-point-record--case (name old new point-needle point-offset &optional mark-needle mark-offset mark-active case-fold)
  (let ((file (expand-file-name (concat name ".txt") revert-point-record--root)))
    `((name . ,name)
      (file . ,(concat "<ROOT>/" name ".txt"))
      (old_text . ,old)
      (new_text . ,new)
      (old . ,(let ((buffer (revert-point-record--prepare file old point-needle point-offset mark-needle mark-offset mark-active)))
                 (unwind-protect (revert-point-record--state buffer)
                   (kill-buffer buffer))))
      (revert . ,(revert-point-record--run 'revert file old new point-needle point-offset mark-needle mark-offset mark-active case-fold))
      (auto_revert . ,(revert-point-record--run 'auto-revert file old new point-needle point-offset mark-needle mark-offset mark-active case-fold))
      (replace_buffer_contents . ,(revert-point-record--run 'replace-buffer-contents file old new point-needle point-offset mark-needle mark-offset mark-active case-fold))
      (insert_file_contents . ,(revert-point-record--run 'insert-file-contents file old new point-needle point-offset mark-needle mark-offset mark-active case-fold)))))

(let ((json-encoding-pretty-print t)
      (cases
       (list
        (revert-point-record--case "edit-strictly-before-point"
          "alpha\none\ntarget\nomega\n" "alpha\nONE!\ntarget\nomega\n" "target" 2)
        (revert-point-record--case "edit-strictly-after-point"
          "alpha\none\ntarget\nomega\n" "alpha\none\ntarget\nOMEGA\n" "target" 2)
        (revert-point-record--case "edits-around-point"
          "alpha\none\ntarget\nomega\n" "ALPHA!\none\ntarget\nOMEGA!\n" "target" 2)
        (revert-point-record--case "same-length-edit-before-point"
          "one\ntwo\nthree\n" "ONE\ntwo\nthree\n" "two" 1)
        (revert-point-record--case "edits-on-both-sides"
          "before\nkeep\nafter\n" "BEFORE!\nkeep\nAFTER!\n" "keep" 2)
        (revert-point-record--case "delete-line-containing-point"
          "first\nremove-me\nlast\n" "first\nlast\n" "remove-me" 4)
        (revert-point-record--case "append-at-end"
          "one\ntwo\n" "one\ntwo\nthree\n" "two" 2)
        (revert-point-record--case "identical-content"
          "one\ntwo\n" "one\ntwo\n" "two" 1)
        (revert-point-record--case "point-at-end-of-buffer"
          "one\ntwo\n" "ONE\ntwo\nthree\n" "two\n" 4)
        (revert-point-record--case "mark-before-point"
          "mark\nchange\npoint\n" "mark\nCHANGED!\npoint\n" "point" 2 "mark" 2 nil)
        (revert-point-record--case "mark-inside-changed-text"
          "before\nchange-here\nafter\n" "before\nCHANGED\nafter\n" "after" 2 "change-here" 5 t)
        (revert-point-record--case "multibyte-before-point"
          "é ñ one\ntarget\n" "e ñ one\ntarget\n" "target" 2)
        (revert-point-record--case "auto-revert-prefix-suffix"
          "one\ntwo\nthree\n" "ONE\ntwo\nthree\nfour\n" "two" 1 "one" 1 nil)
        (revert-point-record--case "large-file-middle-edit"
          (concat (mapconcat (lambda (n) (format "line-%04d\n" n)) (number-sequence 1 2000) "") "")
          (concat (mapconcat (lambda (n) (if (= n 1000) "LINE-1000\n" (format "line-%04d\n" n))) (number-sequence 1 2000) "") "")
          "line-1500" 3)
        ;; Discriminate `case-fold-search`: point and mark each sit inside the
        ;; replacement, for a case-only change and an unrelated replacement.
        (revert-point-record--case "point-case-only-folded" "one\n" "ONE\n" "one" 1 nil nil nil t)
        (revert-point-record--case "point-case-only-sensitive" "one\n" "ONE\n" "one" 1 nil nil nil nil)
        (revert-point-record--case "point-noncase-folded" "one\n" "uvw\n" "one" 1 nil nil nil t)
        (revert-point-record--case "point-noncase-sensitive" "one\n" "uvw\n" "one" 1 nil nil nil nil)
        (revert-point-record--case "mark-inactive-case-only-folded" "one\n" "ONE\n" "one" 1 "one" 1 nil t)
        (revert-point-record--case "mark-inactive-case-only-sensitive" "one\n" "ONE\n" "one" 1 "one" 1 nil nil)
        (revert-point-record--case "mark-active-case-only-folded" "one\n" "ONE\n" "one" 1 "one" 1 t t)
        (revert-point-record--case "mark-active-case-only-sensitive" "one\n" "ONE\n" "one" 1 "one" 1 t nil)
        (revert-point-record--case "mark-inactive-noncase-folded" "one\n" "uvw\n" "one" 1 "one" 1 nil t)
        (revert-point-record--case "mark-inactive-noncase-sensitive" "one\n" "uvw\n" "one" 1 "one" 1 nil nil)
        (revert-point-record--case "mark-active-noncase-folded" "one\n" "uvw\n" "one" 1 "one" 1 t t)
        (revert-point-record--case "mark-active-noncase-sensitive" "one\n" "uvw\n" "one" 1 "one" 1 t nil))))
  (unwind-protect
      (with-temp-file (expand-file-name "revert-point.json" (file-name-directory (or load-file-name buffer-file-name)))
        (insert (json-encode (vconcat cases)) "\n"))
    (delete-directory revert-point-record--root t)))
