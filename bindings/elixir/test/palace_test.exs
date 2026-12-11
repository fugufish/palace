defmodule PalaceTest do
  use ExUnit.Case, async: true
  alias Palace.TestSupport, as: Support

  setup context do
    if context[:no_store] do
      :ok
    else
      path = Support.sqlite_path()
      assert {:ok, handle} = Palace.open_sqlite(path)
      %{path: path, handle: handle, world: Support.world()}
    end
  end

  test "JSON values round trip and core stores JSON bytes", %{path: path, handle: handle, world: world} do
    values = [%{"a" => [1, true, nil, %{"b" => 2.5}]}, ["x", false], "text", true, false, nil, 42, 1.25]

    for {value, index} <- Enum.with_index(values, 1) do
      subject = "subject-#{index}"
      {:ok, %{fact_id: id}} = Palace.assert(handle, Support.assertion(world, %{subject: subject, payload: value}))
      {:ok, %{memories: [%{payload: recalled}]}} = Palace.recall(handle, %{world: world, observer: "observer", subject: subject, at: [1]})
      assert recalled === value
      {bytes, 0} = System.cmd("sqlite3", [path, "SELECT CAST(payload AS TEXT) FROM facts WHERE fact_id = #{id};"])
      assert JSON.decode!(String.trim_trailing(bytes)) === value
    end
  end

  test "invalid terms return exact error and leave history unchanged", %{handle: handle, world: world} do
    {:ok, %{as_of_seq: before, entries: entries}} = Palace.history(handle, world, %{observer: "observer", subject: "subject"})
    for term <- [:not_json, %{foo: 1}, {:a, :b}] do
      assert {:error, error} = Palace.assert(handle, Support.assertion(world, %{payload: term}))
      assert error == %{code: :json_unsupported}
      {:ok, %{as_of_seq: after_seq, entries: after_entries}} = Palace.history(handle, world, %{observer: "observer", subject: "subject"})
      assert after_seq == before
      assert after_entries == entries
    end
  end

  @tag :no_store
  test "DateTime helper preserves microseconds" do
    assert Palace.position_from_datetime(~U[2023-06-09 17:45:00Z]) == [1_686_332_700_000_000]
  end

  test "multicomponent position round trips", %{handle: handle, world: world} do
    {:ok, _} = Palace.assert(handle, Support.assertion(world, %{at: [2, 5]}))
    {:ok, %{at: [2, 5], memories: [%{valid_from: [2, 5]}]}} = Palace.recall(handle, %{world: world, observer: "observer", subject: "subject", at: [2, 5]})
  end

  test "domain errors retain code and message", %{handle: handle, world: world} do
    {:ok, %{fact_id: id}} = Palace.assert(handle, Support.assertion(world, %{key: "slot"}))
    assert {:error, %{code: :duplicate_start, message: message1}} = Palace.assert(handle, Support.assertion(world, %{key: "slot"}))
    assert is_binary(message1) and byte_size(message1) > 0
    assert {:error, %{code: :invalidate_out_of_range, message: message2}} = Palace.invalidate(handle, %{world: world, fact_id: id, at: [1]})
    assert is_binary(message2) and byte_size(message2) > 0
    assert {:error, %{code: :revert_target_missing, message: message3}} = Palace.revert(handle, %{world: world, seq: 999})
    assert is_binary(message3) and byte_size(message3) > 0
  end

  test "export/import round trips a populated SQLite world", %{handle: handle, world: world} do
    {:ok, _} = Palace.assert(handle, Support.assertion(world))
    {:ok, document} = Palace.export(handle, world)
    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    assert {:ok, %{head_seq: _}} = Palace.import(dest_handle, world, document)
  end

  test "recall results are equal before export and after SQLite import", %{handle: handle, world: world} do
    {:ok, _} = Palace.assert(handle, Support.assertion(world, %{payload: %{"value" => "recall-parity"}}))
    {:ok, before} = Palace.recall(handle, %{world: world, observer: "observer", subject: "subject", at: [1]})
    {:ok, document} = Palace.export(handle, world)

    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    {:ok, _} = Palace.import(dest_handle, world, document)
    {:ok, after_import} = Palace.recall(dest_handle, %{world: world, observer: "observer", subject: "subject", at: [1]})
    assert before == after_import
  end

  test "historical recall results are equal after import with as_of_seq and with_previous", %{handle: handle, world: world} do
    {:ok, %{fact_id: first_id}} = Palace.assert(handle, Support.assertion(world, %{key: "slot", payload: "first"}))
    {:ok, %{seq: second_seq}} = Palace.assert(handle, Support.assertion(world, %{key: "slot", at: [2], payload: "second"}))
    {:ok, %{seq: third_seq}} = Palace.assert(handle, Support.assertion(world, %{key: "slot", at: [3], payload: "third"}))
    assert third_seq > second_seq

    options = %{world: world, observer: "observer", subject: "subject", at: [2], as_of_seq: second_seq, with_previous: true}
    {:ok, before} = Palace.recall(handle, options)
    assert %{memories: [%{payload: "second", earlier: [%{id: ^first_id}]}]} = before

    {:ok, document} = Palace.export(handle, world)

    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    {:ok, _} = Palace.import(dest_handle, world, document)
    {:ok, after_import} = Palace.recall(dest_handle, options)
    assert before == after_import
  end

  test "import head sequence result for populated and empty document", %{handle: handle, world: world} do
    {:ok, %{seq: head_seq}} = Palace.assert(handle, Support.assertion(world))
    {:ok, document} = Palace.export(handle, world)
    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    assert {:ok, %{head_seq: ^head_seq}} = Palace.import(dest_handle, world, document)

    {:ok, empty_document} = Palace.export(handle, Support.world())
    {:ok, empty_dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    assert {:ok, %{head_seq: 0}} = Palace.import(empty_dest_handle, Support.world(), empty_document)
  end

  test "malformed binary import rejection", %{path: path, handle: handle, world: world} do
    {:ok, _} = Palace.assert(handle, Support.assertion(world))

    {:ok, %{as_of_seq: before_seq, entries: before_entries}} =
      Palace.history(handle, world, %{observer: "observer", subject: "subject"})

    before_head = worlds_head_seq(path, world)
    assert before_head != "", "world row must exist before the rejected import"

    assert {:error, %{code: :import_invalid}} = Palace.import(handle, world, "not a valid document")

    {:ok, %{as_of_seq: after_seq, entries: after_entries}} =
      Palace.history(handle, world, %{observer: "observer", subject: "subject"})

    assert after_seq == before_seq
    assert after_entries == before_entries
    assert worlds_head_seq(path, world) == before_head
  end

  test "non-binary import rejection", %{handle: handle, world: world} do
    assert {:error, %{code: :import_invalid, message: "document must be a binary"}} =
             Palace.import(handle, world, 123)
  end

  test "non-empty destination rejection", %{handle: handle, world: world} do
    {:ok, _} = Palace.assert(handle, Support.assertion(world))
    {:ok, document} = Palace.export(handle, world)

    dest_world = Support.world()
    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    {:ok, _} = Palace.assert(dest_handle, Support.assertion(dest_world))

    {:ok, %{as_of_seq: before_seq, entries: before_entries}} =
      Palace.history(dest_handle, dest_world, %{observer: "observer", subject: "subject"})

    assert {:error, %{code: :import_not_empty}} = Palace.import(dest_handle, dest_world, document)

    {:ok, %{as_of_seq: after_seq, entries: after_entries}} =
      Palace.history(dest_handle, dest_world, %{observer: "observer", subject: "subject"})

    assert after_seq == before_seq
    assert after_entries == before_entries
  end

  test "unknown-world export and empty-document import", %{path: path, handle: handle} do
    unknown_world = Support.world()
    assert worlds_row_count(path, unknown_world) == "0"

    assert {:ok, empty_document} = Palace.export(handle, unknown_world)

    assert {:ok, %{entries: []}} =
             Palace.history(handle, unknown_world, %{observer: "observer", subject: "subject"})

    assert worlds_row_count(path, unknown_world) == "0"

    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    assert {:ok, %{head_seq: 0}} = Palace.import(dest_handle, Support.world(), empty_document)
  end

  test "all eight valid operations return results", %{handle: handle, world: world} do
    {:ok, %{fact_id: first_id, seq: 1}} = Palace.assert(handle, Support.assertion(world, %{key: "slot", payload: "first"}))
    {:ok, %{fact_id: second_id, seq: 2}} = Palace.assert(handle, Support.assertion(world, %{key: "slot", at: [2], payload: "second"}))
    {:ok, %{as_of_seq: 1, memories: [%{payload: "first"}]}} = Palace.recall(handle, %{world: world, observer: "observer", subject: "subject", at: [2], as_of_seq: 1, with_previous: true})
    {:ok, %{memories: [%{earlier: [%{id: ^first_id}]}]}} = Palace.recall(handle, %{world: world, observer: "observer", subject: "subject", at: [2], with_previous: true})
    {:ok, %{memories: [_]}} = Palace.recall_all(handle, %{world: world, observer: "observer", at: [2]})
    {:ok, %{entries: [_, _]}} = Palace.history(handle, world, %{observer: "observer", subject: "subject"})
    {:ok, %{seq: 3}} = Palace.invalidate(handle, %{world: world, fact_id: second_id, at: [3]})
    {:ok, %{seq: 4}} = Palace.revert(handle, %{world: world, seq: 3})
  end

  defp worlds_row_count(path, world) do
    {output, 0} =
      System.cmd("sqlite3", [path, "SELECT COUNT(*) FROM worlds WHERE world = '#{world}';"])

    String.trim(output)
  end

  defp worlds_head_seq(path, world) do
    {output, 0} =
      System.cmd("sqlite3", [path, "SELECT head_seq FROM worlds WHERE world = '#{world}';"])

    String.trim(output)
  end
end
