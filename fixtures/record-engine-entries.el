;;; record-engine-entries.el --- Batch record eval-expression echo values -*- lexical-binding: t; -*-
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-engine-entries.el fixtures/engine-entries.json

(require 'cl-lib)
(require 'json)

(defun engine-entries-record--case (name expression)
  (with-temp-buffer
    (switch-to-buffer (current-buffer))
    (insert "unchanged")
    (goto-char (point-min))
    (let ((debug-on-error nil) error echo)
      (condition-case value
          (execute-kbd-macro (vconcat (kbd "M-:") expression (kbd "RET")))
        (error (setq error (error-message-string value))))
      ;; Batch Emacs prints eval-expression's inspected value directly; evaluate the
      ;; same expression again to retain that real inspection text in the fixture.
      (setq echo (condition-case value
                     (prin1-to-string (eval (read expression)))
                   (error (error-message-string value))))
      `((name . ,name)
        (expression . ,expression)
        (echo . ,echo)
        (error . ,error)
        (after . ,(buffer-string))
        (point . ,(1- (point)))))))

(let ((out-file (or (car command-line-args-left) "fixtures/engine-entries.json"))
      (debug-on-error nil)
      (json-encoding-pretty-print t))
  (with-temp-file out-file
    (insert (json-encode
             (vconcat
              (list
               (engine-entries-record--case "integer result" "(+ 1 2)")
               (engine-entries-record--case "string result" "\"hello\"")
               (engine-entries-record--case "nil result" "nil")
               (engine-entries-record--case "evaluation error" "(error \"recorded failure\")"))))
            "\n")))
