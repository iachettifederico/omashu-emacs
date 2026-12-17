;;; record-orderless.el --- Record the user's Orderless completion behavior -*- lexical-binding: t; -*-
;; Run with an isolated HOME and EMACS_ORACLE_ELPA pointing at the package directory.

(require 'cl-lib)
(require 'json)
(require 'package)
(let ((elpa (getenv "EMACS_ORACLE_ELPA")))
  (unless (and elpa (file-directory-p elpa))
    (error "EMACS_ORACLE_ELPA must name the Orderless package directory"))
  (setq package-user-dir elpa))
(package-initialize)
(require 'orderless)

(setq completion-styles '(orderless basic)
      completion-category-defaults nil
      completion-category-overrides '((file (styles partial-completion)))
      completion-ignore-case t
      orderless-matching-styles '(orderless-literal orderless-initialism))

(defun fiachetti/orderless-dispatch (word _index _total)
  "Dispatch Orderless style using the user's configured prefix characters."
  (cond
   ((string-prefix-p "~" word) `(orderless-flex . ,(substring word 1)))
   ((string-prefix-p "=" word) `(orderless-literal . ,(substring word 1)))
   ((string-prefix-p "!" word) `(orderless-without-literal . ,(substring word 1)))))
(setq orderless-style-dispatchers '(fiachetti/orderless-dispatch))

(defun record-orderless--face-name (face)
  (cond ((symbolp face) (symbol-name face))
        ((listp face) (mapconcat #'record-orderless--face-name face ","))
        (t (format "%s" face))))

(defun record-orderless--ranges (candidate)
  (let ((index 0) ranges)
    (while (< index (length candidate))
      (let* ((next (or (next-single-property-change index 'face candidate) (length candidate)))
             (face (get-text-property index 'face candidate)))
        (when face
          (push `((start . ,index) (end . ,next) (face . ,(record-orderless--face-name face))) ranges))
        (setq index next)))
    (nreverse ranges)))

(defun record-orderless--filter (input candidates &optional ignore-case)
  (let ((completion-ignore-case (if (null ignore-case) completion-ignore-case ignore-case)))
    (mapcar #'substring-no-properties (orderless-filter input candidates))))

(defun record-orderless--completions (input candidates &optional table)
  (let* ((completions (completion-all-completions input (or table candidates) nil (length input)))
         (matches (cl-loop for rest on completions while (consp rest) collect (car rest))))
    (mapcar (lambda (candidate)
              `((candidate . ,(substring-no-properties candidate))
                (ranges . ,(vconcat (record-orderless--ranges candidate)))))
            matches)))

(let* ((candidates '("foo-bar-baz" "bar-foo" "foo.bar" "foobarbaz" "fizz-buzz-bang" "Alpha-Foo" "alpha-foo" "src/buffer.rs" "src/completion.rs"))
       (cases `(((name . "empty preserves table order") (input . "") (candidates . ,candidates))
                ((name . "terms match in any order") (input . "foo baz") (candidates . ,candidates))
                ((name . "terms match in reverse order") (input . "baz foo") (candidates . ,candidates))
                ((name . "literal special characters") (input . "foo.bar") (candidates . ,candidates))
                ((name . "initialism") (input . "fbb") (candidates . ,candidates))
                ((name . "flex dispatcher") (input . "~fbb") (candidates . ,candidates))
                ((name . "literal dispatcher") (input . "=foo.bar") (candidates . ,candidates))
                ((name . "exclude dispatcher") (input . "!bar") (candidates . ,candidates))
                ((name . "positive and exclude dispatcher") (input . "foo !bar") (candidates . ,candidates))
                ((name . "case insensitive when completion-ignore-case") (input . "alpha") (candidates . ,candidates))
                ((name . "smart case is sensitive") (input . "Alpha") (candidates . ,candidates))))
       (recorded-cases
        (mapcar (lambda (case)
                  `((name . ,(alist-get 'name case))
                    (input . ,(alist-get 'input case))
                    (orderless_filter . ,(vconcat (record-orderless--filter (alist-get 'input case) (alist-get 'candidates case))))
                    (completion_all_completions . ,(vconcat (record-orderless--completions (alist-get 'input case) (alist-get 'candidates case))))))
                cases))
       (file-candidates '("~/code/my-emacs/" "~/code/misc/" "~/config/my-editor/" "~/docs/manual.txt"))
       (file-input "~/c/m-e")
       (file-table (completion-table-with-metadata file-candidates '((category . file))))
       (file-completions (completion-all-completions file-input file-table nil (length file-input)))
       (file-matches (cl-loop for rest on file-completions while (consp rest)
                              collect (substring-no-properties (car rest))))
       (file-completion-records (record-orderless--completions file-input file-candidates file-table))
       ;; M14 L4: the M2 Ivy matching inputs, re-run under the user's orderless style.
       (ivy (let ((json-array-type 'list)) (json-read-file "fixtures/ivy-matching.json")))
       (ivy-candidates (alist-get 'candidates ivy))
       (ivy-records (mapcar (lambda (case)
                              `((input . ,(alist-get 'input case))
                                (matches . ,(vconcat (record-orderless--filter (alist-get 'input case) ivy-candidates)))))
                            (alist-get 'cases ivy))))
  (with-temp-file "fixtures/orderless.json"
    (insert
     (json-encode
      `((emacs_version . ,emacs-version)
        (orderless_version . ,(package-version-join (package-desc-version (car (cdr (assq 'orderless package-alist))))))
        (completion_ignore_case . t)
        (matching_styles . ["orderless-literal" "orderless-initialism"])
        (cases . ,(vconcat recorded-cases))
        (ivy_inputs . ,(vconcat ivy-records))
        (file . ((input . ,file-input)
                 (candidates . ,(vconcat file-candidates))
                 (completion_all_completions . ,(vconcat file-matches))
                 (matches . ,(vconcat file-completion-records))))))
     "\n")))
