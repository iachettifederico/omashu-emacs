# Recorded personal Org shot macros (M16 S5).
module Editor
  def self.populate_org_shots(argument = prefix_argument || 1)
    step = argument.is_a?(Numeric) ? argument : 1
    source = Buffer.substring(Buffer.point_min, Buffer.point_max)
    point = Buffer.point
    counter = 1
    cursor = 0
    destination = ""
    while (start = source.index("{{{shot(", cursor))
      ending = source.index(")}}}", start)
      break unless ending
      ending += 4
      replacement = "{{{shot(#{counter})}}}"
      destination << source.slice(cursor, start - cursor) << replacement
      point += replacement.length - (ending - start) if start < point
      counter += step
      cursor = ending
    end
    destination << source.slice(cursor, source.length - cursor)
    Buffer.delete_region(Buffer.point_min, Buffer.point_max)
    Buffer.goto(Buffer.point_min)
    Buffer.insert(destination)
    Buffer.goto(point)
  end

  command(:"fiachetti/populate-org-shots") { populate_org_shots }
  command(:"fiachetti/insert-and-populate-org-shots") do
    Buffer.insert("{{{shot()}}}")
    populate_org_shots(true)
  end
end
