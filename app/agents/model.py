def token_usage_from_result(result):
    totals = {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0}
    found = False
    for message in result.get("messages", []):
        if getattr(message, "type", None) != "ai":
            continue
        usage = getattr(message, "usage_metadata", None)
        if not usage:
            usage = (getattr(message, "response_metadata", None) or {}).get("token_usage")
        if not usage:
            continue
        found = True
        totals["input_tokens"] += int(usage.get("input_tokens", usage.get("prompt_tokens", 0)))
        totals["output_tokens"] += int(usage.get("output_tokens", usage.get("completion_tokens", 0)))
        totals["total_tokens"] += int(usage.get("total_tokens", 0))
    if found and not totals["total_tokens"]:
        totals["total_tokens"] = totals["input_tokens"] + totals["output_tokens"]
    return totals if found else None


def make_deepseek_model(api_key, model_name, effort):
    from langchain_openai import ChatOpenAI

    return ChatOpenAI(
        model=model_name,
        base_url="https://api.deepseek.com",
        api_key=api_key,
        reasoning_effort=effort,
        extra_body={"thinking": {"type": "disabled" if effort == "none" else "enabled"}},
        max_tokens=2048 if effort == "none" else (16384 if effort == "max" else 8192),
        timeout=90,
        max_retries=0,
        use_responses_api=False,
    )
