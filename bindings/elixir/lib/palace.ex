defmodule Palace do
  def open_sqlite(_path), do: {:error, %{code: :not_implemented}}
  def open_postgres(_url), do: {:error, %{code: :not_implemented}}
  def assert(_handle, _request), do: {:error, %{code: :not_implemented}}
  def invalidate(_handle, _request), do: {:error, %{code: :not_implemented}}
  def revert(_handle, _request), do: {:error, %{code: :not_implemented}}
  def recall(_handle, _request), do: {:error, %{code: :not_implemented}}
  def recall_all(_handle, _request), do: {:error, %{code: :not_implemented}}
  def history(_handle, _world, _filter), do: {:error, %{code: :not_implemented}}
  def position_from_datetime(_datetime), do: []
end
