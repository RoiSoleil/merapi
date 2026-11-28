package java.util;

public class PatchedHelper {
    public static String describe(List<String> list) {
        return "patched " + list.size() + " " + PatchedHelper.class.getModule().getName();
    }
}
