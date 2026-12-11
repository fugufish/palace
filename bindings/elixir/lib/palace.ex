defmodule Palace do
  alias Palace.{JSONTerm, Native}

  def open_sqlite(path), do: Native.open_sqlite(path)
  def open_postgres(url), do: Native.open_postgres(url)

  def assert(
        handle,
        %{world: world, observer: observer, subject: subject, at: at, payload: payload} = request
      ) do
    case JSONTerm.validate(payload) do
      :ok ->
        Native.assert(handle, world, observer, subject, Map.get(request, :key), at, JSON.encode!(payload))

      {:error, :json_unsupported} -> {:error, %{code: :json_unsupported}}
    end
  end

  def invalidate(handle, %{world: world} = request), do: Native.invalidate(handle, world, request)
  def revert(handle, request), do: Native.revert(handle, request)

  def recall(handle, %{world: world, observer: observer, subject: subject} = request) do
    case Native.recall(handle, world, observer, subject, request) do
      {:ok, %{memories: memories} = result} ->
        {:ok, %{result | memories: Enum.map(memories, &decode_memory/1)}}

      error -> error
    end
  end

  def recall_all(handle, %{world: world, observer: observer} = request) do
    case Native.recall_all(handle, world, observer, request) do
      {:ok, %{memories: memories} = result} ->
        {:ok, %{result | memories: Enum.map(memories, &decode_memory/1)}}

      error -> error
    end
  end

  @spec export(reference(), String.t()) :: {:ok, binary()} | {:error, map()}
  def export(handle, world), do: Native.export(handle, world)

  @spec import(reference(), String.t(), binary()) ::
          {:ok, %{head_seq: non_neg_integer()}} | {:error, map()}
  def import(handle, world, document) when is_binary(document),
    do: Native.import(handle, world, document)

  def import(_handle, _world, _document),
    do: {:error, %{code: :import_invalid, message: "document must be a binary"}}

  def history(handle, world, filter) do
    case Native.history(handle, world, filter) do
      {:ok, %{entries: entries} = result} ->
        {:ok, %{result | entries: Enum.map(entries, &decode_history_entry/1)}}

      error -> error
    end
  end

  def position_from_datetime(%DateTime{} = datetime),
    do: [DateTime.to_unix(datetime, :microsecond)]

  defp decode_memory(%{payload: payload} = memory) do
    memory = %{memory | payload: JSON.decode!(payload)}

    case memory do
      %{earlier: earlier} when is_list(earlier) ->
        %{memory | earlier: Enum.map(earlier, &decode_fact/1)}

      _ -> memory
    end
  end

  defp decode_fact(%{payload: payload} = fact), do: %{fact | payload: JSON.decode!(payload)}

  defp decode_history_entry(%{op: op} = entry) when op in [:invalidate, :revert],
    do: %{entry | payload: nil}

  defp decode_history_entry(%{payload: payload} = entry),
    do: %{entry | payload: JSON.decode!(payload)}
end
