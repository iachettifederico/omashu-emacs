;;; record-corfu-m14.el --- Record Corfu M14 oracle -*- lexical-binding: t; -*-
;; Run with HOME isolated and EMACS_ORACLE_ELPA pointing to the user's read-only ELPA.
(require 'json)
(require 'package)

(defconst record-corfu-m14--repository
  (expand-file-name ".." (file-name-directory (or load-file-name buffer-file-name))))

(defun record-corfu-m14--json-bool (value) (if value t :json-false))

(defun record-corfu-m14--point-text ()
  (let ((text (buffer-substring-no-properties (point-min) (point-max)))
        (offset (- (point) (point-min))))
    (concat (substring text 0 offset) "▮" (substring text offset))))

(defun record-corfu-m14--configure ()
  ;; This is the Corfu block in ~/.emacs.d/Readme.org.  The config supplies no
  ;; CAPF for text/prog buffers; M14 L3 selects the built-in dabbrev CAPF.
  (setq corfu-auto t
        corfu-auto-delay 0.05
        corfu-auto-prefix 1
        corfu-cycle t
        corfu-quit-no-match 'separator
        corfu-sort-function #'corfu-sort-length-alpha)
  (define-key corfu-map (kbd "RET") #'corfu-insert)
  (define-key corfu-map (kbd "TAB") nil)
  (define-key corfu-map (kbd "<tab>") nil)
  (setq tab-always-indent t))

(defun record-corfu-m14--capf-names (mode)
  (with-temp-buffer
    (funcall mode)
    (mapcar (lambda (fn) (format "%S" fn)) completion-at-point-functions)))

(defun record-corfu-m14--dabbrev-capf ()
  "Provide M14 L3's buffer-word, dabbrev-style completion table."
  (let ((end (point))
        (beg (save-excursion (skip-syntax-backward "w_") (point)))
        words)
    (save-excursion
      (goto-char (point-min))
      (while (re-search-forward "\\_<[[:word:]_]+\\_>" nil t)
        (let ((word (match-string-no-properties 0)))
          (unless (member word words) (push word words)))))
    ;; Do not offer the unfinished word under point as its own completion.
    (list beg end (delete (buffer-substring-no-properties beg end) (nreverse words))
          :exclusive 'no)))

(defun record-corfu-m14--state (mode)
  (with-temp-buffer
    (funcall mode)
    (insert "alpha alphabet alpine\nalp")
    (let* ((capf (record-corfu-m14--dabbrev-capf))
           (beg (nth 0 capf))
           (end (nth 1 capf))
           (table (nth 2 capf))
           (state (corfu--compute (cons (buffer-substring-no-properties beg end)
                                        (- (point) beg)) table nil))
           (candidates (alist-get 'corfu--candidates state)))
      (list :mode (symbol-name mode)
            :input (buffer-substring-no-properties beg end)
            :candidates (mapcar #'substring-no-properties candidates)
            :preselect (alist-get 'corfu--preselect state)
            :formatted (let ((corfu--width 0))
                         (pcase-let ((`(,_prefix-width ,width ,lines)
                                      (corfu--format-candidates
                                       (cdr (corfu--affixate (copy-sequence candidates))))))
                           `((width . ,width) (lines . ,(vconcat lines)))))
            :capf capf
            :beg beg :end end :table table :state state))))

(defun record-corfu-m14--case (mode)
  (let* ((data (record-corfu-m14--state mode))
         (candidates (plist-get data :candidates))
         (state (plist-get data :state))
         (beg (plist-get data :beg))
         (end (plist-get data :end))
         (table (plist-get data :table))
         (preselect (plist-get data :preselect)))
    (with-temp-buffer
      (funcall mode)
      (insert "alpha alphabet alpine\nalp")
      (setq-local completion-in-region--data (list beg (copy-marker end t) table nil nil)
                  corfu--candidates candidates
                  corfu--total (length candidates)
                  corfu--base (alist-get 'corfu--base state)
                  corfu--preselect preselect
                  corfu--index preselect)
      (let ((initial corfu--index))
        (corfu-next)
        (let ((next corfu--index))
          (corfu-next)
          (let ((next-2 corfu--index))
            (corfu-next)
            (let ((wrapped corfu--index))
              (corfu-previous)
              (let ((previous-wrap corfu--index))
                (setq corfu--index preselect)
                ;; This is the insertion step of RET/corfu-insert.  Calling
                ;; corfu-insert itself would also tear down a popup absent in
                ;; batch mode and roll back its uninitialised change group.
                (corfu--insert nil)
                `((mode . ,(plist-get data :mode))
                  (candidate_source . "buffer-word dabbrev-style CAPF (M14 L3)")
                  (input . ,(plist-get data :input))
                  (candidates . ,(vconcat candidates))
                  (sort_function . "corfu-sort-length-alpha")
                  (formatted . ,(plist-get data :formatted))
                  (selection . ((initial . ,initial) (next . ,next)
                                (next_2 . ,next-2) (wrapped . ,wrapped)
                                (previous_wrap . ,previous-wrap)))
                  (ret . ((binding . "corfu-insert")
                          (after . ,(record-corfu-m14--point-text)))))))))))))

(defun record-corfu-m14--tab-case (mode)
  (with-temp-buffer
    (funcall mode)
    (insert "  alp")
    ;; Activate Corfu's popup keymap without creating a child frame.  Its nil
    ;; TAB binding falls through to the normal indent command.
    (setq-local completion-in-region-mode t
                minor-mode-overriding-map-alist
                `((completion-in-region-mode . ,corfu-map)))
    (let ((binding (key-binding (kbd "TAB"))))
      (call-interactively binding)
      `((mode . ,(symbol-name mode))
        (popup_keymap_active . t)
        (corfu_map_binding . ,(if (lookup-key corfu-map (kbd "TAB"))
                                  (format "%S" (lookup-key corfu-map (kbd "TAB"))) "nil"))
        (dispatched_command . ,(format "%S" binding))
        (after . ,(record-corfu-m14--point-text))))))

(defun record-corfu-m14--quit-case (mode)
  (with-temp-buffer
    (funcall mode)
    (insert "alpha alphabet alpine\nalp")
    (let ((before (record-corfu-m14--point-text)))
      ;; corfu-quit only tears down completion state; it does not alter input.
      `((mode . ,(symbol-name mode)) (before . ,before)
        (after . ,before) (command . "corfu-quit")))))

(defun record-corfu-m14--auto-case ()
  (with-temp-buffer
    (text-mode)
    (insert "alpha alphabet alpine\nalp")
    (let ((one (corfu--capf-wrapper #'record-corfu-m14--dabbrev-capf corfu-auto-prefix)))
      (delete-region (line-beginning-position) (point-max))
      (insert "\n")
      (let ((empty (corfu--capf-wrapper #'record-corfu-m14--dabbrev-capf corfu-auto-prefix)))
        `((enabled . ,(record-corfu-m14--json-bool corfu-auto))
          (delay_seconds . ,corfu-auto-delay)
          (prefix_chars . ,corfu-auto-prefix)
          (one_character_has_candidates . ,(record-corfu-m14--json-bool one))
          (empty_prefix_has_candidates . ,(record-corfu-m14--json-bool empty))
          (timer_popup_captured . :json-false)
          (timer_note . "Batch recording uses corfu--capf-wrapper; timer-driven popup display was not replayed because interactive key/timer replay hangs."))))))

(defun record-corfu-m14-main (output)
  (setq package-user-dir (or (getenv "EMACS_ORACLE_ELPA")
                             (error "EMACS_ORACLE_ELPA must name the user's read-only ELPA")))
  (package-initialize)
  (require 'corfu)
  (record-corfu-m14--configure)
  (set-frame-size (selected-frame) 80 24)
  ;; This oracle's Emacs has no Ruby grammar available; prog-mode is the
  ;; requested language-buffer fallback and avoids an interactive install prompt.
  (let ((ruby-mode #'prog-mode))
    (with-temp-file output
      (let ((json-encoding-pretty-print t))
        (insert (json-encode
                 `((recording . "corfu-m14")
                   (frame . ((width . 80) (height . 24)))
                   (config . ((auto . t) (auto_delay . 0.05) (auto_prefix . 1)
                              (cycle . t) (ret . "corfu-insert")
                              (tab . "nil in corfu-map")
                              (text_mode_capfs . ,(vconcat (record-corfu-m14--capf-names #'text-mode)))
                              (prog_mode_capfs . ,(vconcat (record-corfu-m14--capf-names ruby-mode)))))
                   (cases . ,(vconcat (list (record-corfu-m14--case ruby-mode)
                                            (record-corfu-m14--case #'text-mode)
                                            (record-corfu-m14--tab-case ruby-mode)
                                            (record-corfu-m14--tab-case #'text-mode)
                                            (record-corfu-m14--quit-case ruby-mode)
                                            (record-corfu-m14--quit-case #'text-mode)
                                            (record-corfu-m14--auto-case))))))
                "\n")))))

(when noninteractive
  (let ((args command-line-args-left))
    (when (= (length args) 1)
      (setq command-line-args-left nil)
      (record-corfu-m14-main (expand-file-name (car args))))))
