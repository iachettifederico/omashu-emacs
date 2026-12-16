;;; parent-directories.cases.el --- M12 S3 real-Emacs find-file cases -*- lexical-binding: t; -*-

((:name "creates missing parent on visit"
  :path "a/b/c.rb")
 (:name "new file keeps existing parent"
  :directories ("existing")
  :path "existing/new.rb")
 (:name "creates every nested parent on visit"
  :path "one/two/three/four.rb")
 (:name "regular file parent reports an error"
  :files (("not-a-directory" . "parent"))
  :path "not-a-directory/child.rb"))
