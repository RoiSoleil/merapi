import java.util.List;
import java.util.Set;

public class Bad extends Base<String> {
    @Override
    public int visit(int a) {
        return 0;
    }
    @Override
    protected Object visit(long a) {
        return null;
    }
    public Object visit(String a, int b) {
        return null;
    }
    public Object visit(String a, long b) {
        return null;
    }
    @Override
    protected Object visit(List<String> a, String b) throws Exception {
        return null;
    }
    public static Object visit(StringBuilder a) {
        return null;
    }
    public Object visit(Set<Integer> a, String[] b) {
        return null;
    }
    public Object visit(Set<String> a) {
        return null;
    }
    @Override
    public Object visit(short a) {
        return null;
    }
}
