import java.util.List;
class A { @SuppressWarnings("rawtypes") List f; @SuppressWarnings("unchecked") List<String> m(List<?> l) { return (List<String>) l; } @SuppressWarnings("unused") void u() { int i = 0; } }
