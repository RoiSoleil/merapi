import java.util.Map;

public class Main {
    static class Node {
        final StringBuilder out = new StringBuilder();

        Node put(String k, String v) {
            out.append(k).append("=s:").append(v).append(' ');
            return this;
        }

        Node put(String k, Integer v) {
            out.append(k).append("=i:").append(v).append(' ');
            return this;
        }

        Node put(String k, Long v) {
            out.append(k).append("=l:").append(v).append(' ');
            return this;
        }

        Node put(String k, byte[] v) {
            out.append(k).append("=b ");
            return this;
        }
    }

    public static void main(String[] args) {
        Map<String, Object> given = Map.of("displayName", "Ann", "x", 3);
        Node n = new Node();
        n.put("displayName", given.get("displayName") instanceof String d ? d : null);
        n.put("missing", given.get("missing") instanceof String d ? d : null);
        n.put("x", !(given.get("x") instanceof Integer i) ? 0 : i + 1);
        System.out.println(n.out.toString().trim());
    }
}
