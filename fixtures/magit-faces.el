;;; magit-faces.el --- Record resolved Magit display faces -*- lexical-binding: t; -*-

;; Usage from the repository root, in a graphical Emacs frame:
;;   emacs -Q -l fixtures/magit-faces.el
;;
;; This deliberately follows fixtures/record-theme.el's theme route rather than
;; loading the user's init file: it loads the user's doom-ir-black configuration
;; (including bold and italic) and the same cached Magit package as the fixtures.
;; If the invocation owns its Emacs process, it writes fixtures/magit-faces.json
;; and exits.  The output contains no machine-specific paths.

(require 'cl-lib)
(require 'json)
(require 'package)

(defconst magit-faces--fixture-files
  '("fixtures/magit-status.json"
    "fixtures/magit-remote.json"
    "fixtures/magit-branch.json"
    "fixtures/magit-log.json"
    "fixtures/magit-rebase.json"
    "fixtures/magit-transient.json"
    "fixtures/buffer-ends.json"))

(defun magit-faces--load-theme ()
  "Load the user's configured GUI theme, following record-theme.el."
  (setq package-user-dir (expand-file-name "~/.emacs.d/elpa"))
  (package-initialize)
  (require 'doom-themes)
  ;; Fixture prompts use the project's Ivy recorder route, so its faces must
  ;; exist before face values that combine an Ivy selection are resolved.
  (let ((package-user-dir (expand-file-name ".cache/ivy-elpa" default-directory)))
    (package-initialize))
  (require 'ivy)
  (setq doom-themes-enable-bold t
        doom-themes-enable-italic t)
  (load-theme 'doom-ir-black t))

(defun magit-faces--load-magit-faces ()
  "Load every library that defines a face used by the Magit fixtures."
  (let ((magit-cache (expand-file-name ".cache/magit-elpa" default-directory)))
    (dolist (package '("magit-20261024.1444" "magit-section-20261024.1048"
                       "with-editor-20260101.1848" "llama-20261001.1538"
                       "cond-let-20261001.1537" "dash-20250312.1307"))
      (add-to-list 'load-path (expand-file-name package magit-cache))))
  (require 'magit)
  (require 'transient)
  (require 'git-commit)
  (require 'git-rebase))

(defun magit-faces--face-value-p (value)
  "Whether VALUE is a textual face value captured by the fixture recorder."
  (and (stringp value)
       (or (facep (intern-soft value))
           (condition-case nil
               (let ((read-value (car (read-from-string value))))
                 (and (listp read-value) read-value))
             (error nil)))))

(defun magit-faces--fixture-face-values ()
  "Return sorted unique face values in all committed Magit fixture fields."
  (let (values)
    (cl-labels ((walk (value)
                  (cond
                   ((vectorp value) (mapc #'walk value))
                   ((consp value)
                    (let* ((key (car value))
                           (key-name (and (or (symbolp key) (stringp key))
                                          (format "%s" key)))
                           (data (cdr value)))
                      (cond
                       ((equal key-name "faces")
                        (dolist (run data)
                          (when (and (listp run) (stringp (nth 2 run)))
                            (push (nth 2 run) values))))
                       ((and key-name (string-match-p "face\\'" key-name))
                        (when (magit-faces--face-value-p data)
                          (push data values)))
                       ;; An alist entry is a dotted pair; descend through its
                       ;; value, not with `mapc' over the dotted pair itself.
                       (key-name (walk data))
                       (t (mapc #'walk value))))))))
      (dolist (file magit-faces--fixture-files)
        (let ((json-object-type 'alist)
              (json-array-type 'list)
              (json-false :false))
          (with-temp-buffer
            (insert-file-contents file)
            (goto-char (point-min))
            (walk (json-read)))))
      (sort (delete-dups values) #'string<))))

(defun magit-faces--read-face (value)
  "Turn recorded textual VALUE back into the face spec Emacs displayed."
  (or (and (facep (intern-soft value)) (intern value))
      (car (read-from-string value))))

(defun magit-faces--face-attribute (face attribute)
  "Resolve ATTRIBUTE for FACE as Emacs's face-list display merge does.

`face-attribute' resolves inherited attributes when its INHERIT argument is t,
while a face list is merged left-to-right for display: the first component that
specifies an attribute wins.  Anonymous property lists participate in that
same merge, so handle them before querying named faces.
"
  (cond
   ((and (listp face) (keywordp (car face))) (plist-get face attribute))
   ((listp face)
    (cl-loop for component in face
             for value = (magit-faces--face-attribute component attribute)
             unless (or (eq value 'unspecified) (null value)) return value))
   (t (face-attribute face attribute nil t))))

(defun magit-faces--attribute (face attribute)
  "Return FACE ATTRIBUTE with inheritance resolved, JSON-safe or nil."
  (let ((value (magit-faces--face-attribute face attribute)))
    (unless (or (eq value 'unspecified) (null value))
      (format "%s" value))))

(defun magit-faces--record (value)
  "Record VALUE's final display attributes, including a composite face list."
  (let ((face (magit-faces--read-face value)))
    `((face . ,value)
      (foreground . ,(magit-faces--attribute face :foreground))
      (background . ,(magit-faces--attribute face :background))
      (weight . ,(magit-faces--attribute face :weight))
      (slant . ,(magit-faces--attribute face :slant))
      (underline . ,(magit-faces--attribute face :underline))
      (inherit . ,(magit-faces--attribute face :inherit)))))

(defun magit-faces-record ()
  "Write the resolved face palette for every face value in Magit fixtures."
  (interactive)
  (unless (display-graphic-p)
    (error "magit-faces: need a graphical frame; terminal colors can differ"))
  (magit-faces--load-theme)
  (magit-faces--load-magit-faces)
  (let* ((values (magit-faces--fixture-face-values))
         (records (mapcar #'magit-faces--record values))
         (json-encoding-pretty-print t))
    (with-temp-file "fixtures/magit-faces.json"
      (insert (json-encode `((theme . "doom-ir-black")
                             (display . "graphic")
                             (faces . ,records)))
              "\n"))
    (message "magit-faces: wrote %d face values" (length records))))

(unless noninteractive
  (unwind-protect
      (magit-faces-record)
    ;; A graphical recorder is launched solely for this capture and must not
    ;; leave a frame open, including when Emacs signals a recording error.
    (kill-emacs 0)))

;;; magit-faces.el ends here
