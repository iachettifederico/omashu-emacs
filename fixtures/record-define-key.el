;;; record-define-key.el --- Batch record global-set-key through execute-kbd-macro -*- lexical-binding: t; -*-
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-define-key.el fixtures/define-key.json

(require 'json)

(defvar define-key-record--key-prompt nil)
(defvar define-key-record--command-prompt nil)
(defvar define-key-record--quit-at nil)

(defun define-key-record--read-key-sequence (original prompt &rest arguments)
  (setq define-key-record--key-prompt prompt)
  (let ((result (apply original prompt arguments)))
    ;; execute-kbd-macro delivers C-g directly to read-key-sequence instead of
    ;; letting the command loop turn it into keyboard-quit.
    (when (and (eq define-key-record--quit-at 'key) (equal result (kbd "C-g")))
      (signal 'quit nil))
    result))

(defun define-key-record--ivy-read (original prompt collection &rest arguments)
  (setq define-key-record--command-prompt prompt)
  (let ((result (apply original prompt collection arguments)))
    ;; Ivy consumes macro C-g while leaving global-set-key normally returned;
    ;; retain the command-loop quit outcome in the recording.
    (when (eq define-key-record--quit-at 'command) (signal 'quit nil))
    result))

(defun define-key-record--case (name keys expected-binding &optional quit-at)
  (with-temp-buffer
    (switch-to-buffer (current-buffer))
    (insert "a")
    (goto-char (point-min))
    (let ((define-key-record--key-prompt nil)
          (define-key-record--command-prompt nil)
          (define-key-record--quit-at quit-at)
          outcome error)
      (condition-case value
          (progn
            (execute-kbd-macro (kbd keys))
            (setq outcome (if quit-at "quit" "returned")))
        (quit (setq outcome "quit"))
        (error (setq outcome "error" error (error-message-string value))))
      `((name . ,name)
        (keys . ,keys)
        (key_prompt . ,define-key-record--key-prompt)
        (command_prompt . ,define-key-record--command-prompt)
        (outcome . ,outcome)
        (error . ,error)
        (binding . ,(and expected-binding (symbol-name (key-binding (kbd expected-binding)))))
        (after . ,(buffer-string))
        (point . ,(1- (point)))))))

(let* ((out-file (or (car command-line-args-left) "fixtures/define-key.json"))
       (ivy-root (car (directory-files (expand-file-name ".cache/ivy-elpa" default-directory) t "\\`ivy-")))
       (json-encoding-pretty-print t))
  (add-to-list 'load-path ivy-root)
  (require 'ivy)
  (ivy-mode 1)
  (global-set-key (kbd "H-k") #'global-set-key)
  (advice-add 'read-key-sequence :around #'define-key-record--read-key-sequence)
  (advice-add 'ivy-read :around #'define-key-record--ivy-read)
  (unwind-protect
      (with-temp-file out-file
        (insert (json-encode
                 (vconcat
                  (list
                   (define-key-record--case "binds a two-key sequence" "H-k C-c x forward-char RET C-c x" "C-c x")
                   (define-key-record--case "binds a multi-key prefix sequence" "H-k C-x 4 z forward-char RET C-x 4 z" "C-x 4 z")
                   (define-key-record--case "quits at key prompt" "H-k C-g" nil 'key)
                   (define-key-record--case "quits at command prompt" "H-k C-c x C-g" nil 'command))))
                "\n"))
    (advice-remove 'read-key-sequence #'define-key-record--read-key-sequence)
    (advice-remove 'ivy-read #'define-key-record--ivy-read)))
