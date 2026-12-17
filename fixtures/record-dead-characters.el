;;; record-dead-characters.el --- Record iso-transl input through keyboard macros -*- lexical-binding: t; -*-
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-dead-characters.el fixtures/dead-characters.json

(require 'json)
(require 'iso-transl)

(defun dead-characters-record--case (name keys)
  (with-temp-buffer
    (switch-to-buffer (current-buffer))
    (let (error-text)
      (condition-case error
          (execute-kbd-macro (kbd keys))
        (error (setq error-text (error-message-string error))))
      `((name . ,name)
        (keys . ,keys)
        (after . ,(buffer-string))
        (point . ,(1- (point)))
        (message . ,(current-message))
        (error . ,error-text)))))

(let ((out-file (or (car command-line-args-left) "fixtures/dead-characters.json"))
      (json-encoding-pretty-print t))
  (with-temp-file out-file
    (insert (json-encode
             (vconcat
              (list
               (dead-characters-record--case "C-x 8 apostrophe e inserts e acute" "C-x 8 ' e")
               (dead-characters-record--case "C-x 8 grave a inserts a grave" "C-x 8 ` a")
               (dead-characters-record--case "C-x 8 quote u inserts u umlaut" "C-x 8 \" u")
               (dead-characters-record--case "C-x 8 tilde n inserts n tilde" "C-x 8 ~ n")
               (dead-characters-record--case "dead acute e inserts e acute" "<dead-acute> e")
               (dead-characters-record--case "dead grave a inserts a grave" "<dead-grave> a")
               (dead-characters-record--case "dead diaeresis u inserts u umlaut" "<dead-diaeresis> u")
               (dead-characters-record--case "dead tilde n inserts n tilde" "<dead-tilde> n")
               (dead-characters-record--case "undefined compose continuation reports an error" "C-x 8 ' q"))))
            "\n")))
