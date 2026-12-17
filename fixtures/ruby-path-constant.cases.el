((:name "region path to constant"
  :mode ruby-mode
  :before "before ◆foo/bar_baz/qux▮ after"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o n")
 (:name "region constant to path"
  :mode ruby-mode
  :before "before ◆Foo::BarBaz::Qux▮ after"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o p")
 (:name "symbol path segment to constant"
  :mode ruby-mode
  :before "foo/bar_b▮az/qux"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o n")
 (:name "symbol constant segment to path"
  :mode ruby-mode
  :before "Foo::BarB▮az::Qux"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o p")
 (:name "region digits and acronym path to constant"
  :mode ruby-mode
  :before "◆foo2/html_parser/api_client▮"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o n")
 (:name "region digits and acronym constant to path"
  :mode ruby-mode
  :before "◆Foo2::HTMLParser::APIClient▮"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o p")
 (:name "already converted path command input"
  :mode ruby-mode
  :before "◆Foo::BarBaz▮"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o n")
 (:name "already converted constant command input"
  :mode ruby-mode
  :before "◆foo/bar_baz▮"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t)
          (define-key ruby-mode-map (kbd "H-o n") #'fiachetti/ruby-path-to-constant)
          (define-key ruby-mode-map (kbd "H-o p") #'fiachetti/ruby-constant-to-path))
  :keys "H-o p")
 (:name "outside ruby mode key is unbound"
  :mode fundamental-mode
  :before "foo/bar_baz▮"
  :setup ((load (expand-file-name "fixtures/ruby-path-constant-support.el" (getenv "PWD")) nil t))
  :keys "H-o n"))
