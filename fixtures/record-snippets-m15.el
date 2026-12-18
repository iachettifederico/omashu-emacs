;;; record-snippets-m15.el --- Record yasnippet M15 oracle -*- lexical-binding: t; -*-
;; Run with HOME isolated, EMACS_ORACLE_ELPA and SNIPPET_SOURCE_DIR supplied.
(require 'cl-lib)
(require 'json)
(require 'package)

(defconst record-snippets-m15--headers '("key" "name" "condition" "expand-env" "type" "binding" "group"))

(defun record-snippets-m15--ruby-mode ()
  (if (and (fboundp 'ruby-ts-mode) (fboundp 'treesit-language-available-p)
           (treesit-language-available-p 'ruby))
      #'ruby-ts-mode
    #'ruby-mode))

(defun record-snippets-m15--ruby-buffer ()
  (funcall (record-snippets-m15--ruby-mode))
  ;; The user's snippets are stored in ruby-ts-mode; use that directory when
  ;; batch Emacs falls back to ruby-mode because its grammar is unavailable.
  (yas-minor-mode 1)
  (when (eq major-mode 'ruby-mode) (yas-activate-extra-mode 'ruby-ts-mode)))

(defun record-snippets-m15--redact (text)
  (let ((result text))
    (setq result (replace-regexp-in-string
                  "[[:alnum:]._%+-]+@[[:alnum:].-]+\\.[[:alpha:]]+" "[REDACTED-EMAIL]" result))
    (replace-regexp-in-string (regexp-opt (delete "" (list (user-login-name) (user-full-name))) (quote words)) "[REDACTED-NAME]" result t)))

(defun record-snippets-m15--relative (path root)
  (file-relative-name path root))

(defun record-snippets-m15--body (contents)
  (if (string-match "^# --[ \t]*\n" contents)
      (substring contents (match-end 0))
    ""))

(defun record-snippets-m15--headers-in (contents)
  (let (out)
    (dolist (header record-snippets-m15--headers)
      (when (string-match (concat "^# " (regexp-quote header) ":\\(.*\\)$") contents)
        (push (cons header (record-snippets-m15--redact (string-trim (match-string 1 contents)))) out)))
    (nreverse out)))

(defun record-snippets-m15--features (body)
  (let (features expressions)
    (when (string-match-p "\\$[0-9]" body) (push "fields" features))
    (when (string-match-p "\\$0\\>" body) (push "final_tabstop" features))
    (when (string-match-p "\\${[0-9]+:" body) (push "default_fields" features))
    (when (string-match-p "\\${[0-9]+/\\|\\${[0-9]+:\\$(" body) (push "transforms" features))
    (when (string-match-p "\\${[0-9]+:[^}]*\\${[0-9]" body) (push "nested_fields" features))
    (when (string-match-p "yas-selected-text" body) (push "selected_text" features))
    (let ((start 0))
      (while (string-match "`\\([^`]+\\)`" body start)
        (push (record-snippets-m15--redact (match-string 1 body)) expressions)
        (setq start (match-end 0))))
    (let ((start 0))
      (while (string-match "\\$(\\([^)]*\\))" body start)
        (push (record-snippets-m15--redact (match-string 1 body)) expressions)
        (setq start (match-end 0))))
    (when expressions (push "elisp_expressions" features))
    ;; A repeated numbered reference is a mirror unless its only use is its definition.
    (let ((numbers (make-hash-table :test #'equal)) (start 0))
      (while (string-match "\\$\\(?:{\\)?\\([0-9]+\\)" body start)
        (puthash (match-string 1 body) (1+ (gethash (match-string 1 body) numbers 0)) numbers)
        (setq start (match-end 0)))
      (maphash (lambda (_ count) (when (> count 1) (push "mirrors" features))) numbers))
    (list (delete-dups (nreverse features)) (delete-dups (nreverse expressions)))))

(defun record-snippets-m15--inventory (source)
  (let (snippets parents expressions)
    (dolist (path (directory-files-recursively source "" nil))
      (let ((relative (record-snippets-m15--relative path source)))
        (cond
         ((string-match-p "/?\\.yas-parents\\'" relative)
          (push `((mode . ,(file-name-directory relative))
                  (parents . ,(split-string (with-temp-buffer (insert-file-contents path) (buffer-string)) "[ \t\n]+" t))) parents))
         ((and (not (string-match-p "/\\.yas-\\|/\\.#\|\\`\\." relative))
               (not (file-directory-p path)))
          (let* ((contents (with-temp-buffer (insert-file-contents path) (buffer-string)))
                 (body (record-snippets-m15--body contents))
                 (result (record-snippets-m15--features body))
                 (entry `((mode . ,(or (car (split-string relative "/")) ""))
                          (file . ,relative)
                          (headers . ,(record-snippets-m15--headers-in contents))
                          (features . ,(vconcat (car result))))))
            (dolist (expression (cadr result)) (push expression expressions))
            (push entry snippets))))))
    `((recording . "snippets-m15-inventory")
      (snippets . ,(vconcat (nreverse snippets)))
      (parent_modes . ,(vconcat (nreverse parents)))
      (distinct_elisp_expressions . ,(vconcat (delete-dups (nreverse expressions)))))))

(defun record-snippets-m15--copy (source target relative)
  (let ((dest (expand-file-name relative target)))
    (make-directory (file-name-directory dest) t)
    (copy-file (expand-file-name relative source) dest t)))

(defun record-snippets-m15--snapshot ()
  (let* ((field (yas-current-field))
         (number (and field (yas--field-number field))))
    `((text . ,(record-snippets-m15--redact (buffer-substring-no-properties (point-min) (point-max))))
      (point . ,(- (point) (point-min)))
      (active_field . ,(or number :json-null))
      (snippet_active . ,(if (yas-active-snippets) t :json-false)))))

(defun record-snippets-m15--expand-case ()
  (with-temp-buffer
    (record-snippets-m15--ruby-buffer)
    (insert "def")
    (let ((expanded (yas-expand)))
      (unless expanded (error "The copied def snippet did not expand"))
      (let ((after-expand (record-snippets-m15--snapshot)))
        (let ((field (yas-current-field)))
          (delete-region (yas--field-start field) (yas--field-end field)))
        (insert "greet")
        (let ((after-typing (record-snippets-m15--snapshot)))
          (yas-next-field)
          (let ((after-tab (record-snippets-m15--snapshot)))
            (yas-next-field)
            `((expanded . t) (after_expand . ,after-expand)
              (after_typing_field_1 . ,after-typing) (after_tab . ,after-tab)
              (after_exit_at_final_tabstop . ,(record-snippets-m15--snapshot)))))))))

(defun record-snippets-m15--expression-case (relative)
  (when relative
    (with-temp-buffer
      (if (string-prefix-p "ruby-ts-mode/" relative)
          (record-snippets-m15--ruby-buffer)
        (funcall #'text-mode))
      (yas-expand-snippet (record-snippets-m15--body
                           (with-temp-buffer (insert-file-contents (expand-file-name relative (car yas-snippet-dirs))) (buffer-string))))
      `((snippet . ,relative) (expanded_text . ,(record-snippets-m15--redact (buffer-string)))))))

(defun record-snippets-m15--insert-case ()
  (with-temp-buffer
    (record-snippets-m15--ruby-buffer)
    (let (prompt candidates)
      (cl-letf (((symbol-function 'completing-read)
                 (lambda (p collection &rest _)
                   (setq prompt p candidates (all-completions "" collection))
                   (car candidates))))
        (yas-insert-snippet))
      `((prompt . ,prompt) (candidate_names . ,(vconcat candidates))))))

(defun record-snippets-m15--no-match-case ()
  (with-temp-buffer
    (record-snippets-m15--ruby-buffer)
    (insert "no-such-snippet-key")
    (let (messages)
      (cl-letf (((symbol-function 'message) (lambda (format-string &rest args)
                                               (push (apply #'format format-string args) messages))))
        (yas-expand-from-trigger-key))
      `((expanded . :json-false) (message . ,(car messages))))))

(defun record-snippets-m15--parent-case (mode)
  (with-temp-buffer
    (pcase mode
      ('ruby (record-snippets-m15--ruby-buffer))
      ('text (text-mode) (yas-minor-mode 1)))
    (insert "lorem")
    (let ((expanded (yas-expand)))
      `((mode . ,(symbol-name major-mode)) (key . "lorem") (expanded . ,(if expanded t :json-false))
        (text_length . ,(length (buffer-string)))))))

(defun record-snippets-m15-main (inventory-output recording-output)
  (let* ((source (or (getenv "SNIPPET_SOURCE_DIR") (error "SNIPPET_SOURCE_DIR is required")))
         (package-user-dir (or (getenv "EMACS_ORACLE_ELPA") (error "EMACS_ORACLE_ELPA is required")))
         (home (or (getenv "HOME") (error "HOME must be isolated")))
         (copy (make-temp-file "snippets-m15-copy-" t)))
    (unless (file-directory-p home) (error "isolated HOME does not exist"))
    (package-initialize)
    (require 'yasnippet)
    (with-temp-file inventory-output
      (let ((json-encoding-pretty-print t)) (insert (json-encode (record-snippets-m15--inventory source)) "\n")))
    ;; The selected actual snippets exercise fields/final tabstop and inherited lookup.
    (dolist (relative '("ruby-ts-mode/declarations/def.yasnippet"
                        "ruby-ts-mode/cf.yasnippet"
                        "ruby-ts-mode/blocks/do.yasnippet"
                        "ruby-ts-mode/.yas-parents"
                        "text-mode/.yas-parents"
                        "fundamental-mode/lorem.yasnippet"))
      (record-snippets-m15--copy source copy relative))
    (setq yas-snippet-dirs (list copy))
    (yas-reload-all)
    (unwind-protect
        (with-temp-file recording-output
          (let ((json-encoding-pretty-print t))
            (insert (json-encode
                     `((recording . "snippets-m15")
                       (mode . ,(symbol-name (record-snippets-m15--ruby-mode)))
                       (expand_by_key_backtab . ,(record-snippets-m15--expand-case))
                       (elisp_expression . ,(record-snippets-m15--expression-case "ruby-ts-mode/cf.yasnippet"))
                       (transform . ,(record-snippets-m15--expression-case "ruby-ts-mode/blocks/do.yasnippet"))
                       (insert_snippet_control_tab . ,(record-snippets-m15--insert-case))
                       (no_snippet_backtab . ,(record-snippets-m15--no-match-case))
                       (parent_mode . ,(record-snippets-m15--parent-case 'ruby))
                       (text_mode_parent . ,(record-snippets-m15--parent-case 'text)))) "\n")))
      (delete-directory copy t)
      (delete-directory home t))))

(when noninteractive
  (let ((args command-line-args-left))
    (when (= (length args) 2)
      (setq command-line-args-left nil)
      (record-snippets-m15-main (expand-file-name (car args)) (expand-file-name (cadr args))))))
