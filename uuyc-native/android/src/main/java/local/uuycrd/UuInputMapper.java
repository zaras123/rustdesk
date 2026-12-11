package local.uuycrd;

import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;

/** Static-schema translation only. This class does not open a RustDesk session. */
public final class UuInputMapper {
    public static final class Command {
        public final String rustFunction;
        public final Map<String, String> mouse;
        public final String text;

        private Command(String function, Map<String, String> mouse, String text) {
            this.rustFunction = function;
            this.mouse = Collections.unmodifiableMap(new LinkedHashMap<>(mouse));
            this.text = text;
        }
    }

    public Command translate(Map<String, ?> event) {
        if (event == null) throw new IllegalArgumentException("event is null");
        Object action = event.get("action");
        if (!(action instanceof String)) throw new IllegalArgumentException("action must be a string");
        Map<String, String> mouse = new LinkedHashMap<>();
        switch ((String) action) {
            case "finger_move_absolute":
                mouse.put("x", integer(event, "abs_x"));
                mouse.put("y", integer(event, "abs_y"));
                break;
            case "finger_move_relative":
                mouse.put("type", "move_relative");
                mouse.put("x", integer(event, "delta_x"));
                mouse.put("y", integer(event, "delta_y"));
                break;
            case "finger_down":
            case "finger_up":
                int button = event.containsKey("button")
                        ? Integer.parseInt(integer(event, "button")) : 1;
                String name;
                switch (button) {
                    case 1: name = "left"; break;
                    case 2: name = "right"; break;
                    case 4: name = "wheel"; break;
                    default: throw new UnsupportedOperationException("unsupported mouse button: " + button);
                }
                mouse.put("type", "finger_down".equals(action) ? "down" : "up");
                mouse.put("buttons", name);
                break;
            case "two_fingers_scroll":
                // UU and RustDesk units/direction still need device calibration.
                mouse.put("type", "wheel");
                mouse.put("x", integer(event, "delta_x"));
                mouse.put("y", integer(event, "delta_y"));
                break;
            case "text_input":
                Object content = event.get("content");
                if (!(content instanceof String)) throw new IllegalArgumentException("content must be a string");
                return new Command("session_input_string", Collections.emptyMap(), (String) content);
            default:
                // In particular, virtual_keys_config is not yet understood. Never pretend it succeeded.
                throw new UnsupportedOperationException("unmapped UU action: " + action);
        }
        return new Command("session_send_mouse", mouse, null);
    }

    private static String integer(Map<String, ?> event, String name) {
        Object value = event.get(name);
        if (!(value instanceof Byte || value instanceof Short || value instanceof Integer || value instanceof Long)) {
            throw new IllegalArgumentException(name + " must be a 32-bit integer");
        }
        long n = ((Number) value).longValue();
        if (n < Integer.MIN_VALUE || n > Integer.MAX_VALUE) {
            throw new IllegalArgumentException(name + " is outside 32-bit range");
        }
        return Long.toString(n);
    }
}
