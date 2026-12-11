defmodule Palace.ConcurrencyTest do
  use ExUnit.Case, async: false
  alias Palace.TestSupport, as: Support

  test "fifty processes append distinct facts with contiguous ids" do
    path = Support.sqlite_path()
    {:ok, handle} = Palace.open_sqlite(path)
    world = Support.world()

    tasks = for n <- 1..50 do
      Task.async(fn -> Palace.assert(handle, Support.assertion(world, %{payload: %{"n" => n}})) end)
    end
    results = Task.await_many(tasks, 15_000)
    assert Enum.all?(results, &match?({:ok, %{fact_id: _, seq: _}}, &1))
    {:ok, %{as_of_seq: 50, entries: entries}} = Palace.history(handle, world, %{observer: "observer", subject: "subject"})
    assert length(entries) == 50
    assert Enum.map(entries, & &1.seq) == Enum.to_list(1..50)
    fact_ids = Enum.map(results, fn {:ok, result} -> result.fact_id end)
    assert Enum.sort(fact_ids) == Enum.to_list(1..50)
    assert Enum.all?(results, fn {:ok, result} -> result.fact_id == result.seq end)
  end

  test "raw SQLite lock blocks a dirty I/O call while normal work completes" do
    path = Support.sqlite_path()
    {:ok, handle} = Palace.open_sqlite(path)
    world = Support.world()
    lock_task = Task.async(fn -> Palace.Native.test_hold_sqlite_lock(path, 500) end)
    assert wait_until_locked(path, 300)

    assert_task = Task.async(fn -> Palace.assert(handle, Support.assertion(world)) end)
    work_task = Task.async(fn -> :crypto.hash(:sha256, "fixed normal scheduler work") end)
    assert {:ok, digest} = Task.yield(work_task, 100)
    assert byte_size(digest) == 32
    assert Task.yield(assert_task, 0) == nil
    assert :ok = Task.await(lock_task, 2_000)
    assert {:ok, %{seq: 1}} = Task.await(assert_task, 5_000)
  end

  defp wait_until_locked(_path, 0), do: false
  defp wait_until_locked(path, remaining) do
    {_, status} = System.cmd("sqlite3", [path, "PRAGMA busy_timeout=0; BEGIN EXCLUSIVE; ROLLBACK;"], stderr_to_stdout: true)
    if status != 0 do
      true
    else
      Process.sleep(10)
      wait_until_locked(path, remaining - 10)
    end
  end
end
