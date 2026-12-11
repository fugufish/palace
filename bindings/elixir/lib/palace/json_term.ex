defmodule Palace.JSONTerm do
  def validate(term) when term in [true, false, nil], do: :ok
  def validate(term) when is_binary(term) do
    if String.valid?(term), do: :ok, else: unsupported()
  end

  def validate(term) when is_integer(term) or is_float(term), do: :ok

  def validate([]), do: :ok

  def validate([head | tail]) do
    with :ok <- validate(head), do: validate(tail)
  end

  def validate(map) when is_map(map) and not is_struct(map) do
    if Enum.all?(map, fn {key, value} ->
         is_binary(key) and String.valid?(key) and validate(value) == :ok
       end),
      do: :ok,
      else: unsupported()
  end

  def validate(_term), do: unsupported()

  defp unsupported, do: {:error, :json_unsupported}
end
