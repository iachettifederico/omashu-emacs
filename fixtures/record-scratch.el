;;; record-scratch.el --- Record Emacs scratch/lisp-interaction shapes -*- lexical-binding: t; -*-

;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-scratch.el fixtures/scratch.json

(load-file ".agents/skills/port-from-emacs/assets/capture.el")

(let* ((out-file (or (car command-line-args-left) "fixtures/scratch.json"))
       (cases-file "fixtures/scratch.cases.el")
       (temporary (make-temp-file "scratch-capture-" nil ".json")))
  (setq command-line-args-left nil
        debug-on-error nil
        eval-expression-debug-on-error nil)
  (port-capture-main cases-file temporary)
  (let ((cases (json-read-file temporary))
        (json-encoding-pretty-print t))
    (with-temp-file out-file
      (insert (json-encode `((initial_scratch_message . ,initial-scratch-message)
                             (emacs_version . ,emacs-version)
                             (cases . ,cases))) "\n"))))
