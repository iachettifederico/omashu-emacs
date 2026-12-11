;;; capture-interactive.el --- Record terminal minibuffer sessions -*- lexical-binding: t; -*-
;; Usage: run assets/record-interactive.sh CASES.el OUT.json (one fresh Emacs per case).
;; Direct use: emacs -nw -Q -l capture-interactive.el CASES.el OUT.json [CASE-INDEX]
;; inside a terminal; with CASE-INDEX only that case is recorded.
;; CASES is a Lisp list.  Each plist has :name, optional :setup forms, a :start
;; form, and :actions.  An action is (:keys "kbd sequence" :snapshot "label")
;; (either key may be omitted).  Snapshots are taken inside the active minibuffer.

(require 'cl-lib)
(require 'json)
(require 'package)

(defvar capture-interactive--root nil)
(defvar capture-interactive--result nil)
(defvar capture-interactive--snapshots nil)
(defvar capture-interactive--snapshot-labels nil)
(defvar capture-interactive--messages nil)
(defvar capture-interactive--stopped nil)
(defvar capture-interactive--target-buffer nil)
(defvar capture-interactive--capture-buffer nil)
(defvar capture-interactive--capture-windows nil)
(defvar capture-interactive--action-commands nil)

(defun capture-interactive--window-snapshot ()
  "Return live non-minibuffer windows ordered from the frame's first window."
  (vconcat
   (mapcar (lambda (window)
             `((buffer . ,(buffer-name (window-buffer window)))
               ;; Without PIXELWISE, `window-edges' uses total terminal columns/lines.
               (edges . ,(vconcat (window-edges window)))
               (selected . ,(if (eq window (selected-window)) t :json-false))
               (point . ,(window-point window))))
           (window-list (selected-frame) 'nomini (frame-first-window)))))

(defun capture-interactive--run-scheduled-command ()
  "Run the next case action through the command loop."
  (call-interactively (pop capture-interactive--action-commands)))

(defun capture-interactive--has-command-action-p (actions)
  "Whether ACTIONS needs the dynamically-installed command-loop bridge."
  (cl-some (lambda (action) (plist-get action :command)) actions))

(defun capture-interactive--render-target-buffer ()
  "Render the recorded editing buffer with point and active mark markers."
  (when (buffer-live-p capture-interactive--target-buffer)
    (with-current-buffer capture-interactive--target-buffer
      (let ((text (buffer-string))
            (pt (1- (point)))
            (mk (and (region-active-p) (1- (mark)))))
        (cond
         ((null mk) (concat (substring text 0 pt) "▮" (substring text pt)))
         ((< mk pt) (concat (substring text 0 mk) "◆"
                            (substring text mk pt) "▮" (substring text pt)))
         (t (concat (substring text 0 pt) "▮"
                    (substring text pt mk) "◆" (substring text mk))))))))

(defun capture-interactive--string (value)
  (and value (substring-no-properties (format "%s" value))))

(defun capture-interactive--snapshot ()
  "Record state at a marker injected after an interactive key sequence."
  (let* ((label (or (pop capture-interactive--snapshot-labels) "snapshot"))
         (minibuf (window-buffer (minibuffer-window)))
         (in-minibuffer (and (buffer-live-p minibuf)
                             (with-current-buffer minibuf (minibufferp))))
         (all (and (boundp 'ivy--all-candidates) ivy--all-candidates))
         (index (and (boundp 'ivy--index) ivy--index))
         (candidates (mapcar #'capture-interactive--string all))
         (text (and in-minibuffer (with-current-buffer minibuf
                                   (buffer-substring-no-properties (point-min) (point-max)))))
         (contents (and in-minibuffer (minibuffer-contents-no-properties)))
         (display-lines (and contents (cdr (split-string contents "\n"))))
         (selected (and index (nth index display-lines))))
    (push (append
           `((label . ,label)
             (prompt . ,(and in-minibuffer (capture-interactive--string (minibuffer-prompt))))
             (display_prompt . ,(and text (car (split-string text "\n"))))
             (contents . ,contents)
             (minibuffer_text . ,text)
             (candidate_lines . ,(vconcat display-lines))
             (selected_index . ,index)
             (selected . ,selected)
             (ivy_height . ,(and (boundp 'ivy-height) ivy-height)))
           (when capture-interactive--capture-buffer
             `((buffer . ,(capture-interactive--render-target-buffer))))
           (when capture-interactive--capture-windows
             `((windows . ,(capture-interactive--window-snapshot))))
           )
          capture-interactive--snapshots)))

(defun capture-interactive--marker-command ()
  (interactive)
  (capture-interactive--snapshot))

(defun capture-interactive--record-message (format-string &rest args)
  (when format-string
    (let ((text (apply #'format-message format-string args)))
      (unless (string-empty-p text) (push text capture-interactive--messages)))))

(defun capture-interactive--inject (events)
  ;; This timer runs only once the command loop is blocked in the minibuffer.
  (setq unread-command-events (append events unread-command-events)))

(defun capture-interactive--schedule-actions (actions)
  "Inject each action separately; run its snapshot after Ivy's post-command hook."
  (let ((delay 0.15))
    (dolist (action actions)
      (when-let* ((keys (plist-get action :keys)))
        (run-at-time delay nil #'capture-interactive--inject (append (kbd keys) nil)))
      (when-let* ((command (plist-get action :command)))
        (setq capture-interactive--action-commands
              (append capture-interactive--action-commands (list command)))
        (run-at-time delay nil #'capture-interactive--inject (list 'f23)))
      (when-let* ((label (plist-get action :snapshot)))
        (run-at-time (+ delay 0.06) nil
                     (lambda ()
                       (setq capture-interactive--snapshot-labels (list label))
                       (capture-interactive--snapshot))))
      (setq delay (+ delay 0.18)))))

(defun capture-interactive--stop-kill-emacs (&rest _args)
  (setq capture-interactive--stopped t)
  (signal 'capture-interactive-stop nil))

(define-error 'capture-interactive-stop "capture stop")

(defun capture-interactive--make-modified-buffer ()
  (let ((file (expand-file-name ".cache/ivy-files/quit.txt" capture-interactive--root)))
    (find-file file)
    (erase-buffer)
    (insert "modified\n")
    (set-buffer-modified-p t)))

(defun capture-interactive--run-case (case)
  (let* ((capture-interactive--result nil)
         (capture-interactive--snapshots nil)
         (capture-interactive--snapshot-labels nil)
         (capture-interactive--messages nil)
         (capture-interactive--stopped nil)
         (capture-interactive--capture-windows nil)
         (capture-interactive--action-commands nil)
         (outcome "returned")
         (err nil)
         ;; Errors the command loop reports (e.g. undo-tree's "No further undo information")
         ;; never go through `message'; :capture-errors records them via command-error-function.
         (command-errors nil)
         (command-error-function
          (if (plist-get case :capture-errors)
              (let ((original command-error-function))
                (lambda (data context signal)
                  (push (error-message-string data) command-errors)
                  (funcall original data context signal)))
            command-error-function))
         (_ nil))
    ;; Keep ivy defaults (e.g. ivy-count-format "%-4d "); cases override them in :setup.
    (ivy-mode 1)
    (global-set-key [f24] #'capture-interactive--marker-command)
    ;; Do not define this interactive command for ordinary cases: it would appear
    ;; in M-x and alter recordings that do not use :command actions.
    (when (capture-interactive--has-command-action-p (plist-get case :actions))
      (fset 'capture-interactive--run-scheduled-command
            (lambda ()
              (interactive)
              (call-interactively (pop capture-interactive--action-commands))))
      (global-set-key [f23] #'capture-interactive--run-scheduled-command))
    (advice-add 'message :before #'capture-interactive--record-message)
    (advice-add 'kill-emacs :around #'capture-interactive--stop-kill-emacs)
    (unwind-protect
        (condition-case e
            (progn
              (dolist (form (plist-get case :setup)) (eval form t))
              (setq capture-interactive--target-buffer (current-buffer)
                    capture-interactive--capture-buffer (plist-get case :capture-buffer)
                    capture-interactive--capture-windows (plist-get case :capture-windows))
              (capture-interactive--schedule-actions (plist-get case :actions))
              (eval (plist-get case :start) t))
          (quit (setq outcome "quit"))
          (capture-interactive-stop (setq outcome "kill-emacs"))
          (error (setq outcome "error" err (error-message-string e))))
      (advice-remove 'message #'capture-interactive--record-message)
      (advice-remove 'kill-emacs #'capture-interactive--stop-kill-emacs))
    `((name . ,(plist-get case :name))
      (outcome . ,outcome)
      (result . ,(capture-interactive--string capture-interactive--result))
      (error . ,err)
      (messages . ,(vconcat (nreverse capture-interactive--messages)))
      ,@(when (plist-get case :capture-errors)
          `((command_errors . ,(vconcat (nreverse command-errors)))))
      (snapshots . ,(vconcat (nreverse capture-interactive--snapshots))))))

(defun capture-interactive-main (cases-file out-file &optional case-index)
  (setq capture-interactive--root default-directory)
  (setq package-user-dir (expand-file-name ".cache/ivy-elpa" capture-interactive--root))
  (package-initialize)
  (require 'ivy)
  (let* ((cases (with-temp-buffer (insert-file-contents cases-file) (read (current-buffer))))
         (requires (delete-dups
                    (cl-mapcan (lambda (case) (copy-sequence (plist-get case :requires))) cases)))
         (cases (if case-index (list (nth case-index cases)) cases)))
    (when requires
      (let ((package-user-dir (expand-file-name "~/.emacs.d/elpa")))
        (package-initialize)
        (mapc #'require requires)))
    (let ((results (mapcar #'capture-interactive--run-case cases))
         (json-encoding-pretty-print t))
      (with-temp-file out-file (insert (json-encode (vconcat results)) "\n"))
      (kill-emacs 0))))

(when (memq (length command-line-args-left) '(2 3))
  (let ((args command-line-args-left))
    (setq command-line-args-left nil)
    (capture-interactive-main (expand-file-name (nth 0 args)) (expand-file-name (nth 1 args))
                              (and (nth 2 args) (string-to-number (nth 2 args))))))

;;; capture-interactive.el ends here
