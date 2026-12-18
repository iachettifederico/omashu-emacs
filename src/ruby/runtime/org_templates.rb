# Recorded Org structure-template configuration (M16 S2).  The alist stays in
# user-config-shaped Ruby data; only the recorded key chooser is executable.
module Editor
  ORG_STRUCTURE_TEMPLATE_ALIST = [
    ["-", "src"], ["q", "quote"], ["v", "verse"], ["r", "src ruby"],
    ["l", "src emacs-lisp"], ["s", "src sh"], ["C", "comment"],
    ["e", "example"], ["h", "export html"], ["a", "export ascii"],
    ["c", "center"], ["E", "export"]
  ]
  ORG_STRUCTURE_TEMPLATE_CANDIDATES = ["r", "-", "a", "c", "C", "e", "E", "h", "l", "q", "s", "v"]

  command("org-insert-structure-template") do
    key = completing_read("Key: ", ORG_STRUCTURE_TEMPLATE_CANDIDATES)
    opening = key == "-" || key == "C" || key == "E" ? "#+BEGIN_#{key}\n" : "#+begin_#{key}\n"
    closing = key == "-" || key == "C" || key == "E" ? "#+END_#{key}\n" : "#+end_#{key}\n"
    if Buffer.region_active? && Buffer.mark
      start, ending = [Buffer.point, Buffer.mark].minmax
      following_newline = Buffer.substring(ending, [ending + 1, Buffer.point_max].min) == "\n"
      Buffer.goto(start)
      Buffer.insert(opening)
      Buffer.goto(ending + opening.length)
      Buffer.insert(following_newline ? "\n" + closing.slice(0, closing.length - 1) : "\n" + closing)
      Buffer.goto(start + opening.length)
    else
      Buffer.insert(opening + closing)
      Buffer.goto(Buffer.point - closing.length)
    end
  end

  bind_in_mode("org-mode", "C-c C-,", "org-insert-structure-template")
end
