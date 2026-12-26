import java.util.*;
class A {
  void m(Object o) {
    ((List<String>) o).size();
    List<String> l = ((List<String>) o);
    l = (((List<String>) o));
    for (String s : (List<String>) o) { }
    if (((Map<String, Boolean>) o).get("")) { }
    l.addAll(((List<String>) o));
    Object p = (o == null) ? ((List<String>) o) : (List<String>) l;
    ((List<String>) o).forEach(x -> { });
    synchronized ((List<String>) o) { }
    switch (((Map<String, Integer>) o).get("")) { }
  }
}
