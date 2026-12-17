;; -*- lexical-binding: t; -*-

(defun fiachetti/ruby--snake-to-camel (s)
  "Convert snake_case string S to CamelCase."
  (mapconcat #'capitalize (split-string s "_") ""))

(defun fiachetti/ruby--camel-to-snake (s)
  "Convert CamelCase string S to snake_case."
  (let ((case-fold-search nil))
    (downcase
     (replace-regexp-in-string
      "\\([a-z0-9]\\)\\([A-Z]\\)" "\\1_\\2" s))))

(defun fiachetti/ruby-path-to-constant ()
  "Convert a Ruby-style path to a Ruby constant namespace.

Example:
  abc_def/ghi_jkl → AbcDef::GhiJkl"
  (interactive)
  (let* ((bounds (if (use-region-p)
                     (cons (region-beginning) (region-end))
                   (bounds-of-thing-at-point 'symbol)))
         (text (and bounds
                    (buffer-substring-no-properties
                     (car bounds) (cdr bounds)))))
    (when text
      (let* ((segments (split-string text "/"))
             (camelized (mapcar #'fiachetti/ruby--snake-to-camel segments))
             (result (string-join camelized "::")))
        (delete-region (car bounds) (cdr bounds))
        (insert result)))))

(defun fiachetti/ruby-constant-to-path ()
  "Convert a Ruby constant namespace to a Ruby-style path.

Example:
  AbcDef::GhiJkl → abc_def/ghi_jkl"
  (interactive)
  (let* ((bounds (if (use-region-p)
                     (cons (region-beginning) (region-end))
                   (bounds-of-thing-at-point 'symbol)))
         (text (and bounds
                    (buffer-substring-no-properties
                     (car bounds) (cdr bounds)))))
    (when text
      (let* ((segments (split-string text "::"))
             (underscored (mapcar #'fiachetti/ruby--camel-to-snake segments))
             (result (string-join underscored "/")))
        (delete-region (car bounds) (cdr bounds))
        (insert result)))))
