;;; record-interface-tweaks.el --- Record S2 interface behavior -*- lexical-binding: t; -*-
;; Usage: EMACS_ORACLE_ELPA=<user elpa> HOME=$(mktemp -d) env -u GIT_EDITOR devenv shell -- emacs --batch -Q -l fixtures/record-interface-tweaks.el fixtures/interface-tweaks.json
;; The temporary HOME keeps package and user-init state isolated; the configured
;; packages below are read only and only provide the user's recorded theme.

(require 'json)
(require 'package)
(setq package-user-dir (or (getenv "EMACS_ORACLE_ELPA") (error "set EMACS_ORACLE_ELPA to the user's read-only elpa directory")))
(package-initialize)
(require 'doom-themes)
(setq doom-themes-enable-bold t
      doom-themes-enable-italic t)
(load-theme 'doom-ir-black t)

(defun record-interface-tweaks--color (value)
  (unless (or (null value) (eq value 'unspecified)) (format "%s" value)))

(defun record-interface-tweaks--face (face)
  (list (cons 'foreground (record-interface-tweaks--color (face-attribute face :foreground nil t)))
        (cons 'background (record-interface-tweaks--color (face-attribute face :background nil t)))
        (cons 'weight (record-interface-tweaks--color (face-attribute face :weight nil t)))
        (cons 'slant (record-interface-tweaks--color (face-attribute face :slant nil t)))
        (cons 'underline (record-interface-tweaks--color (face-attribute face :underline nil t)))
        (cons 'inverse-video (record-interface-tweaks--color (face-attribute face :inverse-video nil t)))))

(defun record-interface-tweaks--case (name text point)
  (let ((buffer (generate-new-buffer " *show-paren-record*")))
    (unwind-protect
        (with-current-buffer buffer
          (switch-to-buffer buffer)
          (insert text)
          (goto-char point)
          (let ((result (show-paren--default))
                (overlay show-paren--overlay))
            (list (cons 'name name)
                  (cons 'text text)
                  (cons 'point point)
                  (cons 'default_result result)
                  (cons 'match_start (and (overlayp overlay) (overlay-start overlay)))
                  (cons 'match_end (and (overlayp overlay) (overlay-end overlay)))
                  (cons 'face (and (overlayp overlay) (overlay-get overlay 'face))))))
      (kill-buffer buffer))))

(show-paren-mode 1)
(let ((json-encoding-pretty-print t)
      (output (or (car command-line-args-left) "fixtures/interface-tweaks.json")))
  (with-temp-file output
    (insert (json-encode
             `((show_paren_face . ,(record-interface-tweaks--face 'show-paren-match))
               (show_paren . ,(list
                                (record-interface-tweaks--case "after closer" "(x)" 4)
                                (record-interface-tweaks--case "before opener" "(x)" 1)
                                (record-interface-tweaks--case "nested after closer" "([x])" 5))))))
    (insert "\n")))
