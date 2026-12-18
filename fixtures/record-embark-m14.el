;;; record-embark-m14.el --- Record Embark M14 terminal oracle -*- lexical-binding: t; -*-
(require 'cl-lib)
(require 'json)
(require 'package)

(defvar record-embark-m14--root nil)
(defvar record-embark-m14--snapshots nil)
(defvar record-embark-m14--case nil)
(defvar record-embark-m14--output nil)
(defvar record-embark-m14--outcome "recorded")
(defvar record-embark-m14--error nil)

(defun record-embark-m14--normalize (value)
  (cond
   ((stringp value)
    (replace-regexp-in-string (regexp-quote record-embark-m14--root) "<RUN>" value t t))
   ((consp value) (cons (record-embark-m14--normalize (car value))
                        (record-embark-m14--normalize (cdr value))))
   ((vectorp value) (vconcat (mapcar #'record-embark-m14--normalize value)))
   (t value)))

(defun record-embark-m14--buffer ()
  (with-current-buffer (window-buffer (selected-window))
    `((name . ,(buffer-name))
      (mode . ,(symbol-name major-mode))
      (point . ,(point))
      (text . ,(buffer-substring-no-properties (point-min) (point-max))))))

(defun record-embark-m14--minibuffer ()
  (when-let ((window (active-minibuffer-window)))
    (with-current-buffer (window-buffer window)
      `((prompt . ,(minibuffer-prompt))
        (contents . ,(minibuffer-contents-no-properties))
        (candidates . ,(vconcat (mapcar (lambda (candidate)
                                          (substring-no-properties
                                           (if (fboundp 'consult--tofu-strip)
                                               (consult--tofu-strip candidate)
                                             candidate)))
                                        (and (boundp 'vertico--candidates)
                                             vertico--candidates))))
        (index . ,(and (boundp 'vertico--index) vertico--index))))))

(defun record-embark-m14--bindings ()
  (vconcat
   (mapcar (lambda (key)
             `((key . ,key) (command . ,(format "%S" (key-binding (kbd key) t)))) )
           '("d" "r" "h" "E" "e" "RET"))))

(defun record-embark-m14-snapshot (label &optional files)
  (push `((label . ,label)
          (message . ,(current-message))
          (minibuffer . ,(record-embark-m14--minibuffer))
          (bindings . ,(record-embark-m14--bindings))
          (buffers . ,(vconcat (mapcar #'buffer-name (buffer-list))))
          (buffer . ,(record-embark-m14--buffer))
          ,@(when files `((files . ,files))))
    record-embark-m14--snapshots))

(defun record-embark-m14--inject (keys)
  (setq unread-command-events (append (kbd keys) unread-command-events)))

(defun record-embark-m14--write-and-exit ()
  (with-temp-file record-embark-m14--output
    (insert (json-encode
             (vector (record-embark-m14--normalize
                      `((name . ,(symbol-name (nth record-embark-m14--case record-embark-m14--cases)))
                        (outcome . ,record-embark-m14--outcome)
                        (error . ,record-embark-m14--error)
                        (files . ,(vconcat (directory-files record-embark-m14--root nil "\\`[^.]")))
                        (snapshots . ,(vconcat (nreverse record-embark-m14--snapshots))))))) "\n"))
  (kill-emacs 0))

(defun record-embark-m14--schedule (actions)
  (let ((delay 0.2))
    (dolist (action actions)
      (pcase action
        (`(:key ,keys) (run-at-time delay nil #'record-embark-m14--inject keys))
        (`(:snapshot ,label) (run-at-time delay nil #'record-embark-m14-snapshot label))
        (`(:finish) (run-at-time delay nil #'record-embark-m14--write-and-exit)))
      (setq delay (+ delay 0.22)))))

(defun record-embark-m14--setup ()
  (setq package-user-dir (getenv "EMACS_ORACLE_ELPA"))
  (package-initialize)
  (require 'vertico) (require 'orderless) (require 'consult)
  (require 'embark) (require 'embark-consult)
  (vertico-mode 1)
  (setq completion-styles '(orderless basic)
        completion-category-defaults nil
        completion-category-overrides '((file (styles partial-completion))))
  (setq orderless-matching-styles '(orderless-literal orderless-initialism))
  (setq orderless-style-dispatchers
        '((lambda (word _index _total)
            (cond ((string-prefix-p "~" word) `(orderless-flex . ,(substring word 1)))
                  ((string-prefix-p "=" word) `(orderless-literal . ,(substring word 1)))
                  ((string-prefix-p "!" word) `(orderless-without-literal . ,(substring word 1)))))))
  (global-set-key (kbd "C-.") #'embark-act)
  (global-set-key (kbd "C-;") #'embark-dwim)
  (global-set-key (kbd "C-h B") #'embark-bindings))

(defun record-embark-m14--file-candidate ()
  (let ((path (expand-file-name "embark-delete.txt" record-embark-m14--root)))
    (with-temp-file path (insert "delete me\n"))
    (setq default-directory record-embark-m14--root)
    (record-embark-m14--schedule
     `((:key "C-x C-f") (:key "embark-delete.txt") (:snapshot "file-candidate")
       (:key "C-.") (:snapshot "file-action-menu") (:key "d") (:key "y")
       (:snapshot "after-delete-file") (:finish)))
    (call-interactively #'find-file)))

(defun record-embark-m14--command-candidate ()
  (record-embark-m14--schedule
   '((:key "M-x") (:key "forward-char") (:snapshot "command-candidate")
     (:key "C-.") (:snapshot "command-action-menu") (:key "h")
     (:snapshot "after-describe-command") (:finish)))
  (call-interactively #'execute-extended-command))

(defun record-embark-m14--dwim-file ()
  (let ((path (expand-file-name "dwim.txt" record-embark-m14--root)))
    (with-temp-file path (insert "dwim file\n"))
    (switch-to-buffer (get-buffer-create "*embark dwim*"))
    (erase-buffer) (insert (concat "open " path)) (goto-char (point-min)) (search-forward "dwim.txt")
    (record-embark-m14--schedule
     '((:key "C-;") (:snapshot "after-dwim-file") (:finish)))
    (recursive-edit)))

(defun record-embark-m14--bindings-global ()
  (record-embark-m14--schedule
   '((:key "C-u C-h B") (:snapshot "global-bindings-candidates") (:finish)))
  (recursive-edit))

(defun record-embark-m14--ripgrep-export ()
  (let ((root (expand-file-name "grep-project" record-embark-m14--root)))
    (make-directory root t)
    (with-temp-file (expand-file-name "alpha.txt" root) (insert "alpha needle\n"))
    (with-temp-file (expand-file-name "beta.txt" root) (insert "beta needle\n"))
    (setq default-directory root)
    (record-embark-m14--schedule
     '((:key "C-c r") (:key "needle") (:snapshot "ripgrep-candidates")
       (:key "C-.") (:snapshot "ripgrep-action-menu") (:key "E")
       (:snapshot "after-ripgrep-export") (:finish)))
    (call-interactively #'consult-ripgrep)))

(defun record-embark-m14--buffer-export ()
  (switch-to-buffer (get-buffer-create "m14 export alpha")) (erase-buffer) (insert "alpha\n")
  (switch-to-buffer (get-buffer-create "m14 export beta")) (erase-buffer) (insert "beta\n")
  (switch-to-buffer "m14 export alpha")
  (record-embark-m14--schedule
   '((:key "C-x b") (:snapshot "buffer-candidates")
     (:key "C-.") (:snapshot "buffer-action-menu") (:key "E")
     (:snapshot "after-buffer-export") (:finish)))
  (call-interactively #'consult-buffer))

(defconst record-embark-m14--cases
  '(record-embark-m14--file-candidate record-embark-m14--command-candidate
    record-embark-m14--dwim-file record-embark-m14--bindings-global
    record-embark-m14--ripgrep-export record-embark-m14--buffer-export))

(defun record-embark-m14-main (output index)
  (setq record-embark-m14--root default-directory
        record-embark-m14--snapshots nil
        record-embark-m14--output output
        record-embark-m14--case index
        record-embark-m14--outcome "recorded"
        record-embark-m14--error nil)
  (record-embark-m14--setup)
  (condition-case err
      (funcall (nth index record-embark-m14--cases))
    (quit (setq record-embark-m14--outcome "quit")
          ;; Embark exits its source minibuffer before some actions (including
          ;; delete, describe, and export); let the already scheduled action,
          ;; snapshot, and finish timers drain in the top-level command loop.
          (sit-for 2)
          (record-embark-m14--write-and-exit))
    (error (setq record-embark-m14--outcome "error"
                 record-embark-m14--error (error-message-string err))
           (record-embark-m14--write-and-exit))))
