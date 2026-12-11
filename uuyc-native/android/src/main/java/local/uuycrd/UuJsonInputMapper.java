package local.uuycrd;

import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.Map;
import org.json.JSONException;
import org.json.JSONObject;

/** Android parsing boundary; output still needs an authenticated native-core transport. */
public final class UuJsonInputMapper {
    private final UuInputMapper mapper = new UuInputMapper();

    public UuInputMapper.Command translate(String rawEvent) throws JSONException {
        JSONObject json = new JSONObject(rawEvent);
        Map<String, Object> values = new LinkedHashMap<>();
        Iterator<String> keys = json.keys();
        while (keys.hasNext()) {
            String key = keys.next();
            values.put(key, json.get(key));
        }
        return mapper.translate(values);
    }
}
