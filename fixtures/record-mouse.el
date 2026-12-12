;;; record-mouse.el --- record xterm SGR mouse command-loop behavior -*- lexical-binding: t; -*-
;; Usage: script -qec "TERM=xterm-256color emacs -nw -Q -l fixtures/record-mouse.el fixtures/mouse.cases.el fixtures/mouse.json" /dev/null
;;
;; Every SGR sequence enters `unread-command-events', then xterm-mouse-mode's
;; input-decode-map converts it into ordinary command-loop mouse events.  Do not
;; replace this with synthesized event objects: click count and drag tracking
;; are input-decoder behavior.  Coordinates are 1-based terminal cells; the GUI
;; converts pixels to renderer cells before using the same fixture actions.

(require 'json)
(require 'mouse)

(defvar record-mouse--snapshots nil)
(defvar record-mouse--target nil)
(defvar record-mouse--done nil)
;; Wheel cases opt in so legacy mouse.json retains byte-for-byte stability.
(defvar record-mouse--capture-window-state nil)
(defvar record-mouse--capture-kill-ring nil)
;; A case may opt into its existing fixture normalizer.  It is deliberately
;; applied only after point/mark markers have been inserted, so marker offsets
;; always remain offsets into the original buffer text.
(defvar record-mouse--normalizer nil)
(defvar record-mouse--capture-target nil)
;; Candidate recordings opt in: legacy fixtures must retain their exact JSON shape.
(defvar record-mouse--capture-minibuffer nil)
(defvar record-mouse--cases-directory nil)

(defun record-mouse--feed (bytes)
  (setq unread-command-events (append unread-command-events (listify-key-sequence bytes))))

(defun record-mouse--normalize-ivy (text)
  "Remove machine-specific Ivy paths and ls owner/group fields from an opted-in snapshot."
  (let ((text (replace-regexp-in-string "/[^[:space:]\\n]*/\\.cache/ivy-files" "<IVY>" text)))
    (replace-regexp-in-string "^\\(  [bcdlps-][^[:space:]\\n]*[[:space:]]+[^[:space:]\\n]+[[:space:]]+\\)[^[:space:]\\n]+[[:space:]]+[^[:space:]\\n]+" "\\1user group" text)))

(defun record-mouse--normalize (value)
  (if (and record-mouse--normalizer (stringp value))
      (funcall record-mouse--normalizer value)
    value))

(defun record-mouse--render (buffer)
  (with-current-buffer buffer
    (let* ((text (buffer-substring-no-properties (point-min) (point-max)))
           (point (1- (point))) (mark (and (region-active-p) (1- (mark))))
           (rendered (if mark
                         (if (< mark point) (concat (substring text 0 mark) "◆" (substring text mark point) "▮" (substring text point))
                           (concat (substring text 0 point) "▮" (substring text point mark) "◆" (substring text mark)))
                       (concat (substring text 0 point) "▮" (substring text point)))))
      (record-mouse--normalize rendered))))

(defun record-mouse--fake-cursors ()
  ;; The package's overlay list is display state; keep a recorder failure here
  ;; from discarding genuine command-loop results while the Rust replay format is
  ;; still being introduced.
  (ignore-errors
    (when (fboundp 'mc/all-fake-cursors)
      (vconcat (sort (delq nil (mapcar (lambda (cursor)
                                         (let ((position (overlay-get cursor 'point)))
                                           (and (markerp position) (marker-position position)
                                                `((point . ,(1- (marker-position position)))))))
                                       (mc/all-fake-cursors)))
                          (lambda (left right) (< (alist-get 'point left) (alist-get 'point right))))))))

(defun record-mouse--window-state (window)
  (with-current-buffer (window-buffer window)
    `((buffer . ,(buffer-name))
      (edges . ,(vconcat (window-edges window)))
      (selected . ,(if (eq window (selected-window)) t :json-false))
      ;; Emacs reports window-start as a one-based buffer position; fixtures use
      ;; zero-based character offsets like point.
      (window_start . ,(1- (window-start window)))
      (window_hscroll . ,(window-hscroll window))
      (text_scale_mode_amount . ,(if (boundp 'text-scale-mode-amount) text-scale-mode-amount 0)))))

(defun record-mouse--fixture-relative-name (path)
  (when (and path (boundp 'dired-record-root))
    (file-relative-name path dired-record-root)))

(defun record-mouse--snapshot (label)
  (let* ((window (selected-window)) (buffer (window-buffer window))
         (region (with-current-buffer buffer (and (region-active-p) (buffer-substring-no-properties (region-beginning) (region-end)))))
         (snapshot `((label . ,label) (buffer . ,(buffer-name buffer)) (after . ,(record-mouse--render buffer))
                     (point . ,(with-current-buffer buffer (1- (point))))
                     (mark . ,(with-current-buffer buffer (and (region-active-p) (1- (mark)))))
                     (active . ,(with-current-buffer buffer (if (region-active-p) t :json-false)))
                     (region . ,region) (selected_window . ,(vconcat (window-edges window)))
                     (fake_cursors . ,(record-mouse--fake-cursors)))))
    (when record-mouse--capture-target
      (setq snapshot (append snapshot `((selected_buffer . ,(buffer-name buffer))
                                        (visited_file . ,(or (record-mouse--fixture-relative-name (buffer-file-name buffer))
                                                              (record-mouse--fixture-relative-name default-directory)))))))
    (when record-mouse--capture-minibuffer
      (setq snapshot
            (append snapshot
                    `((minibuffer_active . ,(if (active-minibuffer-window) t :json-false))
                      (ivy_index . ,(and (boundp 'ivy--index) ivy--index))
                      (ivy_text . ,(record-mouse--normalize (and (boundp 'ivy-text) ivy-text)))
                      (ivy_selected_candidate . ,(record-mouse--normalize (and (boundp 'ivy-last) ivy-last
                                                                                 (fboundp 'ivy-state-current)
                                                                                 (ivy-state-current ivy-last))))))))
    (when record-mouse--capture-kill-ring
      (setq snapshot (append snapshot `((kill_ring_head . ,(car kill-ring))))))
    (when record-mouse--capture-window-state
      (setq snapshot (append snapshot `((windows . ,(vconcat (mapcar #'record-mouse--window-state (window-list))))))))
    (push snapshot record-mouse--snapshots)))

(defun record-mouse--parse-markers (text)
  (let ((point (string-match-p "▮" text)) (mark (string-match-p "◆" text)))
    (list (replace-regexp-in-string "[▮◆]" "" text) point mark)))

(defun record-mouse--setup-buffer (case)
  (pcase-let ((`(,text ,point ,mark) (record-mouse--parse-markers (plist-get case :before))))
    ;; Fresh buffers per case: minor modes from one case (e.g. line numbers) must not leak.
    (dolist (name (list "*mouse-record*" "*mouse-other*")) (when (get-buffer name) (kill-buffer name)))
    (setq kill-ring nil)
    (setq record-mouse--target (get-buffer-create "*mouse-record*"))
    (switch-to-buffer record-mouse--target)
    (erase-buffer) (insert text) (goto-char (+ (point-min) (or point 0)))
    (when mark (set-mark (+ (point-min) mark)) (activate-mark))
    (dolist (form (plist-get case :setup)) (eval form t))))

;; Cases run from timers on Emacs's top-level command loop, one after another: the
;; decoded mouse events must be read by the real command loop (no nested recursive-edit
;; during startup), exactly as in an interactive session.
(defvar record-mouse--results nil)

(defun record-mouse--run (cases out-file)
  (if (null cases)
      (let ((json-encoding-pretty-print t))
        (with-temp-file out-file (insert (json-encode (vconcat (nreverse record-mouse--results))) "\n"))
        (kill-emacs 0))
    (let ((case (car cases)) (at 0.35))
      (setq record-mouse--snapshots nil
            record-mouse--capture-window-state (plist-get case :capture-window-state)
            record-mouse--capture-kill-ring (plist-get case :capture-kill-ring)
            record-mouse--normalizer (plist-get case :normalize)
            record-mouse--capture-target (plist-get case :capture-target)
            record-mouse--capture-minibuffer (plist-get case :capture-minibuffer))
      (delete-other-windows) (record-mouse--setup-buffer case)
      (dolist (action (plist-get case :actions))
        (dolist (event (plist-get action :events))
          (setq at (+ at (car event)))
          (run-at-time at nil #'record-mouse--feed (cadr event)))
        (setq at (+ at 0.25))
        (run-at-time at nil #'record-mouse--snapshot (or (plist-get action :snapshot) "after"))
        (setq at (+ at 0.15)))
      (run-at-time at nil
                   (lambda ()
                     (push `((name . ,(plist-get case :name)) (before . ,(plist-get case :before))
                             (snapshots . ,(vconcat (nreverse record-mouse--snapshots))))
                           record-mouse--results)
                     (record-mouse--run (cdr cases) out-file))))))

;; setq, not a let binding: cases run later from timers, after this form has returned.
(let* ((cases-file (pop command-line-args-left)) (out-file (expand-file-name (pop command-line-args-left)))
       (cases (with-temp-buffer (insert-file-contents cases-file) (read (current-buffer)))))
  (setq record-mouse--cases-directory (file-name-directory (expand-file-name cases-file)))
  (menu-bar-mode -1) (xterm-mouse-mode 1)
  (run-at-time 0.3 nil #'record-mouse--run cases out-file))
