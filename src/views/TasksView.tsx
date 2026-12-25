import { useCallback, useEffect, useMemo, useState } from "react";
import { call, errorMessage } from "../lib/api";
import { formatDateTime, fromLocalInput, toLocalInput } from "../lib/format";
import { useApp } from "../state/AppProvider";
import { Icon } from "../components/Icon";
import { Empty } from "../components/ui";
import { Modal } from "../components/Modal";
import type { ChecklistItem, Task, TaskCounts } from "../lib/types";

type Filter = "open" | "doing" | "done" | "all";

const blankDraft = (): Partial<Task> => ({
  title: "",
  notes: "",
  priority: "normal",
  dueAt: null,
  checklist: [],
});

export function TasksView() {
  const { toast, refreshCounts, dataVersion } = useApp();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [counts, setCounts] = useState<TaskCounts | null>(null);
  const [filter, setFilter] = useState<Filter>("open");
  const [draftTitle, setDraftTitle] = useState("");
  const [draftPriority, setDraftPriority] = useState<"low" | "normal" | "high">("normal");
  const [editing, setEditing] = useState<Task | null>(null);
  const [editForm, setEditForm] = useState<Partial<Task>>(blankDraft());
  const [checkText, setCheckText] = useState("");
  const [deleteTask, setDeleteTask] = useState<Task | null>(null);

  const load = useCallback(async () => {
    try {
      const [list, taskCounts] = await Promise.all([
        call<Task[]>("tasks_list"),
        call<TaskCounts>("task_counts"),
      ]);
      setTasks(list);
      setCounts(taskCounts);
    } catch (error) {
      toast("error", errorMessage(error));
    }
  }, [toast]);

  useEffect(() => {
    void load();
  }, [load, dataVersion]);

  const create = async () => {
    if (!draftTitle.trim()) return;
    try {
      await call("task_create", { input: { title: draftTitle.trim(), priority: draftPriority } });
      setDraftTitle("");
      setDraftPriority("normal");
      await load();
      await refreshCounts();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const patch = async (task: Task, changes: Record<string, unknown>) => {
    try {
      await call("task_update", { id: task.id, patch: changes });
      await load();
      await refreshCounts();
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const openEdit = (task: Task) => {
    setEditing(task);
    setEditForm({ ...task });
    setCheckText("");
  };

  const saveEdit = async () => {
    if (!editing) return;
    try {
      await call("task_update", {
        id: editing.id,
        patch: {
          title: editForm.title ?? editing.title,
          notes: editForm.notes ?? "",
          priority: editForm.priority ?? "normal",
          dueAt: editForm.dueAt ?? null,
          checklist: editForm.checklist ?? [],
        },
      });
      setEditing(null);
      await load();
      await refreshCounts();
      toast("ok", "Task updated.");
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  const visible = useMemo(() => {
    if (filter === "all") return tasks;
    return tasks.filter((task) => task.status === filter);
  }, [tasks, filter]);

  const overdue = (task: Task) => task.dueAt && task.status !== "done" && new Date(task.dueAt).getTime() < Date.now();

  return (
    <div className="view tasks">
      <section className="card pad">
        <div className="tasks-toolbar">
          <div className="quick-add grow">
            <input
              className="input"
              placeholder="Add a task… (press Enter)"
              value={draftTitle}
              onChange={(event) => setDraftTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
            <select
              className="select sm"
              value={draftPriority}
              onChange={(event) => setDraftPriority(event.target.value as "low" | "normal" | "high")}
              aria-label="Priority"
            >
              <option value="low">Low</option>
              <option value="normal">Normal</option>
              <option value="high">High</option>
            </select>
            <button type="button" className="btn primary sm" onClick={() => void create()} disabled={!draftTitle.trim()}>
              <Icon name="plus" size={14} /> Add
            </button>
          </div>
          <div className="segmented">
            {(["open", "doing", "done", "all"] as Filter[]).map((value) => (
              <button
                key={value}
                type="button"
                className={`segment${filter === value ? " active" : ""}`}
                onClick={() => setFilter(value)}
              >
                {value === "open" ? "To do" : value === "doing" ? "Doing" : value === "done" ? "Done" : "All"}
                {counts && value !== "all" && (
                  <span style={{ marginLeft: 6, opacity: 0.7 }}>
                    {value === "open" ? counts.open : value === "doing" ? counts.doing : counts.done}
                  </span>
                )}
              </button>
            ))}
          </div>
        </div>
        {counts && counts.overdue > 0 && (
          <p className="field-hint" style={{ marginTop: 8, color: "var(--warn)" }}>
            {counts.overdue} task{counts.overdue > 1 ? "s are" : " is"} overdue.
          </p>
        )}
      </section>

      <section className="card">
        {visible.length === 0 ? (
          <div className="card-body">
            <Empty
              icon="tasks"
              title={filter === "done" ? "Nothing completed yet" : "No tasks here"}
              text={
                filter === "done"
                  ? "Finished tasks will collect here so you can see what you got done."
                  : "Add your first task above. Reminders, checklists and due dates all stay local."
              }
            />
          </div>
        ) : (
          <div className="task-list">
            {visible.map((task) => (
              <div key={task.id} className={`task-item${task.status === "done" ? " done" : ""}`}>
                <button
                  type="button"
                  className={`task-check${task.status === "done" ? " checked" : ""}`}
                  aria-label={task.status === "done" ? "Reopen task" : "Mark done"}
                  onClick={() => void patch(task, { status: task.status === "done" ? "open" : "done" })}
                >
                  {task.status === "done" && <Icon name="check" size={12} />}
                </button>
                <div className="task-main" onClick={() => openEdit(task)} role="button" tabIndex={0} onKeyDown={(event) => { if (event.key === "Enter") openEdit(task); }}>
                  <div className="task-title">{task.title}</div>
                  <div className="task-meta">
                    <span className={`priority-dot ${task.priority}`} />
                    <span>{task.priority}</span>
                    {task.dueAt && (
                      <span className={overdue(task) ? "overdue" : ""}>
                        · {overdue(task) ? "Overdue" : "Due"} {formatDateTime(task.dueAt)}
                      </span>
                    )}
                    {task.checklist.length > 0 && (
                      <span>
                        · {task.checklist.filter((item) => item.done).length}/{task.checklist.length} steps
                      </span>
                    )}
                    {task.notes && <span>· has notes</span>}
                  </div>
                </div>
                <div className="task-actions">
                  {task.status !== "doing" && task.status !== "done" && (
                    <button type="button" className="icon-btn" title="Start" onClick={() => void patch(task, { status: "doing" })}>
                      <Icon name="play" size={14} />
                    </button>
                  )}
                  <button type="button" className="icon-btn" title="Edit" onClick={() => openEdit(task)}>
                    <Icon name="edit" size={14} />
                  </button>
                  <button type="button" className="icon-btn danger" title="Delete" onClick={() => setDeleteTask(task)}>
                    <Icon name="trash" size={14} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      {editing && (
        <Modal
          title="Edit task"
          subtitle={`Created ${formatDateTime(editing.createdAt)}`}
          onClose={() => setEditing(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setEditing(null)}>Cancel</button>
              <button type="button" className="btn primary" onClick={() => void saveEdit()}>Save changes</button>
            </>
          }
        >
          <label className="field">
            <span className="field-label">Title</span>
            <input
              className="input"
              value={editForm.title ?? ""}
              onChange={(event) => setEditForm((form) => ({ ...form, title: event.target.value }))}
            />
          </label>
          <label className="field">
            <span className="field-label">Notes</span>
            <textarea
              className="textarea"
              value={editForm.notes ?? ""}
              onChange={(event) => setEditForm((form) => ({ ...form, notes: event.target.value }))}
              placeholder="Anything worth remembering about this task…"
            />
          </label>
          <div className="grid-2">
            <label className="field">
              <span className="field-label">Priority</span>
              <select
                className="select"
                value={editForm.priority ?? "normal"}
                onChange={(event) => setEditForm((form) => ({ ...form, priority: event.target.value as Task["priority"] }))}
              >
                <option value="low">Low</option>
                <option value="normal">Normal</option>
                <option value="high">High</option>
              </select>
            </label>
            <label className="field">
              <span className="field-label">Due</span>
              <input
                type="datetime-local"
                className="input"
                value={toLocalInput(editForm.dueAt ?? null)}
                onChange={(event) => setEditForm((form) => ({ ...form, dueAt: fromLocalInput(event.target.value) }))}
              />
            </label>
          </div>
          <div className="field">
            <span className="field-label">
              Checklist
              <span className="muted-2" style={{ fontWeight: 400 }}>
                {(editForm.checklist ?? []).filter((item) => item.done).length}/{(editForm.checklist ?? []).length} done
              </span>
            </span>
            <div className="checklist">
              {(editForm.checklist ?? []).map((item: ChecklistItem) => (
                <div key={item.id} className="checklist-row">
                  <label className="checkbox">
                    <input
                      type="checkbox"
                      checked={item.done}
                      onChange={() =>
                        setEditForm((form) => ({
                          ...form,
                          checklist: (form.checklist ?? []).map((entry) =>
                            entry.id === item.id ? { ...entry, done: !entry.done } : entry,
                          ),
                        }))
                      }
                    />
                    <span style={{ textDecoration: item.done ? "line-through" : undefined, opacity: item.done ? 0.6 : 1 }}>
                      {item.text}
                    </span>
                  </label>
                  <button
                    type="button"
                    className="icon-btn danger"
                    onClick={() =>
                      setEditForm((form) => ({
                        ...form,
                        checklist: (form.checklist ?? []).filter((entry) => entry.id !== item.id),
                      }))
                    }
                  >
                    <Icon name="close" size={13} />
                  </button>
                </div>
              ))}
              <div className="quick-add">
                <input
                  className="input sm"
                  placeholder="Add a step…"
                  value={checkText}
                  onChange={(event) => setCheckText(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key !== "Enter" || !checkText.trim()) return;
                    setEditForm((form) => ({
                      ...form,
                      checklist: [
                        ...(form.checklist ?? []),
                        { id: `step_${Date.now()}`, text: checkText.trim(), done: false },
                      ],
                    }));
                    setCheckText("");
                  }}
                />
                <button
                  type="button"
                  className="btn sm"
                  onClick={() => {
                    if (!checkText.trim()) return;
                    setEditForm((form) => ({
                      ...form,
                      checklist: [
                        ...(form.checklist ?? []),
                        { id: `step_${Date.now()}`, text: checkText.trim(), done: false },
                      ],
                    }));
                    setCheckText("");
                  }}
                >
                  <Icon name="plus" size={13} />
                </button>
              </div>
            </div>
          </div>
        </Modal>
      )}

      {deleteTask && (
        <Modal
          title="Delete this task?"
          onClose={() => setDeleteTask(null)}
          footer={
            <>
              <button type="button" className="btn ghost" onClick={() => setDeleteTask(null)}>Keep it</button>
              <button
                type="button"
                className="btn danger"
                onClick={async () => {
                  await call("task_delete", { id: deleteTask.id }).catch(() => undefined);
                  setDeleteTask(null);
                  await load();
                  await refreshCounts();
                }}
              >
                Delete
              </button>
            </>
          }
        >
          <p className="muted" style={{ fontSize: "0.86rem" }}>
            “{deleteTask.title}” will be removed permanently.
          </p>
        </Modal>
      )}
    </div>
  );
}
