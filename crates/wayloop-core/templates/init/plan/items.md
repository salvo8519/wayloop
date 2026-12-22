# Plan items

A milestone, an epic, a story or a task proposed before its tracker item exists is one file
`<id>.yaml` in this folder, in the normalised form of its type. Once the tracker item is created,
the tracker is the source and the file is removed, so that no item has two writable copies.

`wayloop validate` checks every plan item of this folder.
