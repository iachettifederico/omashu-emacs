;;; capture-interactive.el --- Record terminal minibuffer sessions -*- lexical-binding: t; -*-
;; Usage: run assets/record-interactive.sh CASES.el OUT.json (one fresh Emacs per case).
;; Direct use: emacs -nw -Q -l capture-interactive.el CASES.el OUT.json [CASE-INDEX]
;; inside a terminal; with CASE-INDEX only that case is recorded.
;; CASES is a Lisp list.  Each plist has :name, optional :setup forms, a :start
;; form, and :actions.  An action is (:keys "kbd sequence" :snapshot "label"
;; :wait SECONDS) (either key may be omitted).  :wait adds time after the
;; action before its snapshot, for asynchronous candidate producers.  Snapshots
;; are taken inside the active minibuffer.  Cases may set :capture-vertico to
;; record Vertico's candidate state instead of Ivy's, :capture-buffer to record
;; the edited buffer at snapshots, and :capture-final-buffer to record the
;; selected buffer text and point after the command returns.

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
(defvar capture-interactive--capture-selected nil)
(defvar capture-interactive--capture-windows nil)
(defvar capture-interactive--capture-vertico nil)
(defvar capture-interactive--capture-final-buffer nil)
(defvar capture-interactive--visible-text nil)
(defvar capture-interactive--normalizer nil)
(defvar capture-interactive--action-commands nil)
(defvar capture-interactive--case nil)
(defvar capture-interactive--cases-file nil)
(defvar capture-interactive--capture-section nil)
(defvar capture-interactive--snapshot-data nil)

(defun capture-interactive--point-snapshot (&optional buffer)
  "Return BUFFER's point as a stable one-based line and zero-based column."
  (with-current-buffer (or buffer capture-interactive--target-buffer)
    (save-excursion
      (let ((position (point)))
        (goto-char position)
        `((line . ,(line-number-at-pos)) (column . ,(current-column)))))))

(defun capture-interactive--section-snapshot (&optional buffer)
  "Return Magit's current section type and value when BUFFER is a Magit buffer."
  (when (and (fboundp 'magit-current-section) (buffer-live-p (or buffer capture-interactive--target-buffer)))
    (with-current-buffer (or buffer capture-interactive--target-buffer)
      (when-let ((section (magit-current-section)))
        `((type . ,(format "%s" (oref section type)))
          (value . ,(format "%s" (oref section value))))))))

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

(defun capture-interactive--visible-buffer-string ()
  "Return the visible portion of the current buffer, without text properties."
  (let ((result nil))
    (save-excursion
      (goto-char (point-min))
      (while (< (point) (point-max))
        (unless (invisible-p (point))
          (push (char-to-string (char-after)) result))
        (forward-char 1)))
    (apply #'concat (nreverse result))))

(defun capture-interactive--visible-offset (position)
  "Return POSITION's offset after invisible text is removed."
  (save-excursion
    (let ((count 0))
      (goto-char (point-min))
      (while (< (point) position)
        (unless (invisible-p (point)) (setq count (1+ count)))
        (forward-char 1))
      count)))

(defun capture-interactive--normalize (value)
  "Apply the current case's optional output normalizer to VALUE."
  (cond
   ((stringp value) (if capture-interactive--normalizer
                        (funcall capture-interactive--normalizer value) value))
   ((consp value) (cons (capture-interactive--normalize (car value))
                        (capture-interactive--normalize (cdr value))))
   ((vectorp value) (vconcat (mapcar #'capture-interactive--normalize value)))
   (t value)))

(defun capture-interactive--render-target-buffer (&optional buffer)
  "Render BUFFER (or the recorded editing buffer) with point and mark markers."
  (let ((buffer (or buffer capture-interactive--target-buffer)))
    (when (buffer-live-p buffer)
      (with-current-buffer buffer
      (let* ((text (if capture-interactive--visible-text
                       (capture-interactive--visible-buffer-string)
                     (buffer-substring-no-properties (point-min) (point-max))))
             (pt (if capture-interactive--visible-text
                     (capture-interactive--visible-offset (point))
                   (1- (point))))
             (mk (and (region-active-p)
                      (if capture-interactive--visible-text
                          (capture-interactive--visible-offset (mark))
                        (1- (mark))))))
        (cond
         ((null mk) (concat (substring text 0 pt) "▮" (substring text pt)))
         ((< mk pt) (concat (substring text 0 mk) "◆"
                            (substring text mk pt) "▮" (substring text pt)))
         (t (concat (substring text 0 pt) "▮"
                    (substring text pt mk) "◆" (substring text mk)))))))))

(defun capture-interactive--string (value)
  (and value (substring-no-properties (format "%s" value))))

(defun capture-interactive--snapshot ()
  "Record state at a marker injected after an interactive key sequence."
  ;; Timer bookkeeping runs between user commands.  Never let its buffer reads
  ;; request command-loop mark deactivation before the next injected key.
  (let ((deactivate-mark nil))
  (let* ((label (or (pop capture-interactive--snapshot-labels) "snapshot"))
         ;; Keep Ivy's legacy inactive-minibuffer snapshots byte-for-byte stable.
         ;; Vertico's no-prompt yank-pop snapshots instead need null minibuffer state.
         (minibuf-window (if capture-interactive--capture-vertico
                             (active-minibuffer-window)
                           (minibuffer-window)))
         (minibuf (and minibuf-window (window-buffer minibuf-window)))
         (in-minibuffer (and (buffer-live-p minibuf)
                             (with-current-buffer minibuf (minibufferp))))
         (text (and in-minibuffer (with-current-buffer minibuf
                                   (buffer-substring-no-properties (point-min) (point-max)))))
         (contents (and in-minibuffer (minibuffer-contents-no-properties)))
         (ivy-index (and (boundp 'ivy--index) ivy--index))
         (display-lines (and contents (cdr (split-string contents "\n"))))
         (vertico-candidates
          (and capture-interactive--capture-vertico
               (boundp 'vertico--candidates)
               (mapcar (lambda (candidate)
                         ;; Consult encodes preview metadata using non-Unicode tofu
                         ;; characters.  Its public display helper removes those;
                         ;; strip them before JSON serialization as well.
                         (capture-interactive--string
                          (if (fboundp 'consult--tofu-strip)
                              (consult--tofu-strip candidate)
                            candidate)))
                       vertico--candidates))))
    (push (append
           (if capture-interactive--capture-vertico
               `((label . ,label)
                 (prompt . ,(and in-minibuffer (capture-interactive--string (minibuffer-prompt))))
                 (contents . ,contents)
                 (candidates . ,(vconcat vertico-candidates))
                 (vertico_index . ,(and (boundp 'vertico--index) vertico--index))
                 (vertico_total . ,(and (boundp 'vertico--total) vertico--total)))
             `((label . ,label)
               (prompt . ,(and in-minibuffer (capture-interactive--string (minibuffer-prompt))))
               (display_prompt . ,(and text (car (split-string text "\n"))))
               (contents . ,contents)
               (minibuffer_text . ,text)
               (candidate_lines . ,(vconcat display-lines))
               (selected_index . ,ivy-index)
               (selected . ,(and ivy-index (nth ivy-index display-lines)))
               (ivy_height . ,(and (boundp 'ivy-height) ivy-height))))
           (when capture-interactive--capture-buffer
             `((buffer . ,(capture-interactive--normalize
                            (capture-interactive--render-target-buffer
                             (and capture-interactive--capture-selected
                                  (window-buffer (selected-window))))))))
           (when capture-interactive--capture-windows
             `((windows . ,(capture-interactive--window-snapshot))))
           (when capture-interactive--capture-section
             `((point . ,(capture-interactive--point-snapshot
                          (and capture-interactive--capture-selected (window-buffer (selected-window)))))
               (section . ,(capture-interactive--section-snapshot
                            (and capture-interactive--capture-selected (window-buffer (selected-window)))))))
           (when capture-interactive--snapshot-data
             (funcall capture-interactive--snapshot-data))
           )
          capture-interactive--snapshots))))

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
        (run-at-time (+ delay (or (plist-get action :wait) 0) 0.06) nil
                     (lambda ()
                       (setq capture-interactive--snapshot-labels (list label))
                       (capture-interactive--snapshot))))
      (setq delay (+ delay 0.18 (or (plist-get action :wait) 0))))
    ;; Some non-minibuffer cases deliberately enter `recursive-edit' so actions
    ;; are dispatched through the normal command loop.  Leave it after capture.
    (when (plist-get capture-interactive--case :recursive-edit)
      (run-at-time (+ delay (or (plist-get capture-interactive--case :end-delay) 0))
                   nil #'capture-interactive--inject (list ?\C-])))))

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
         (capture-interactive--capture-selected nil)
         (capture-interactive--capture-vertico nil)
         (capture-interactive--capture-final-buffer nil)
         (capture-interactive--visible-text nil)
         ;; Setup may emit messages (e.g. package loading); normalize those too.
         (capture-interactive--normalizer (plist-get case :normalize))
         (capture-interactive--action-commands nil)
         (capture-interactive--case case)
         (capture-interactive--capture-section nil)
         (capture-interactive--snapshot-data nil)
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
    ;; Ivy remains the default recorder display; Vertico cases opt in explicitly.
    (unless (or (plist-get case :capture-vertico) (plist-get case :no-ivy))
      (ivy-mode 1))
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
                    capture-interactive--capture-selected (plist-get case :capture-selected)
                    capture-interactive--capture-windows (plist-get case :capture-windows)
                    capture-interactive--capture-vertico (plist-get case :capture-vertico)
                    capture-interactive--capture-final-buffer (plist-get case :capture-final-buffer)
                    capture-interactive--visible-text (plist-get case :visible-text)
                    capture-interactive--capture-section (plist-get case :capture-section)
                    capture-interactive--snapshot-data (plist-get case :snapshot-data)
                    capture-interactive--normalizer (plist-get case :normalize))
              (capture-interactive--schedule-actions (plist-get case :actions))
              (eval (plist-get case :start) t)
              (when capture-interactive--capture-final-buffer
                (setq capture-interactive--target-buffer (current-buffer))))
          (quit (setq outcome (if (plist-get case :recursive-edit) "returned" "quit")))
          (capture-interactive-stop (setq outcome "kill-emacs"))
          (error (setq outcome "error" err (error-message-string e))))
      (advice-remove 'message #'capture-interactive--record-message)
      (advice-remove 'kill-emacs #'capture-interactive--stop-kill-emacs))
    (capture-interactive--normalize
     `((name . ,(plist-get case :name))
      (outcome . ,outcome)
      (result . ,(capture-interactive--normalize
                  (capture-interactive--string capture-interactive--result)))
      (error . ,(capture-interactive--normalize err))
      (messages . ,(vconcat (mapcar #'capture-interactive--normalize
                                    (nreverse capture-interactive--messages))))
      ,@(when capture-interactive--capture-final-buffer
          `((final_buffer . ,(capture-interactive--render-target-buffer))))
      ,@(when (plist-get case :capture-errors)
          `((command_errors . ,(vconcat (nreverse command-errors)))))
      (snapshots . ,(vconcat (nreverse capture-interactive--snapshots)))))))

(defun capture-interactive-main (cases-file out-file &optional case-index)
  (setq capture-interactive--root default-directory
        capture-interactive--cases-file (expand-file-name cases-file))
  (setq package-user-dir
        (expand-file-name (or (getenv "RECORD_INTERACTIVE_PACKAGE_DIR")
                              ".cache/ivy-elpa")
                          capture-interactive--root))
  (package-initialize)
  (let* ((cases (with-temp-buffer (insert-file-contents cases-file) (read (current-buffer))))
         (cases (if case-index (list (nth case-index cases)) cases))
         (requires (delete-dups
                    (cl-mapcan (lambda (case) (copy-sequence (plist-get case :requires))) cases))))
    (when (cl-some (lambda (case) (not (or (plist-get case :capture-vertico)
                                             (plist-get case :no-ivy)))) cases)
      (require 'ivy))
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
