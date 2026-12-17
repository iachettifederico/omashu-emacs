;;; record-file-modes.el --- Record S13 associations from real Emacs -*- lexical-binding: t; -*-
;;
;; Run with an isolated HOME:
;; HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q \
;;   -l fixtures/record-file-modes.el fixtures/file-modes.json

(require 'json)
(load (expand-file-name "record-file-modes-support.el"
                        (file-name-directory load-file-name)) nil nil t)

(let* ((out-file (or (car command-line-args-left) "fixtures/file-modes.json"))
       ;; Every named case is drawn from S13 or the user's Extra file extensions.
       (files '("foo.js" "foo.jsx" "foo.html" "foo.html.erb"
                "Makefile" "GNUmakefile" "foo.mk" "foo.yml" "foo.yaml"
                "default.nix" "Dockerfile" "Dockerfile.dev" "foo.dockerfile"
                "journal.ledger" "foo.journal"))
       (cases (mapcar (lambda (file)
                        `((file . ,file)
                          (mode . ,(symbol-name
                                     (assoc-default file auto-mode-alist #'string-match)))))
                      files)))
  (setq command-line-args-left nil)
  (let ((json-encoding-pretty-print t))
    (with-temp-file out-file
      (insert (json-encode cases) "\n"))))
