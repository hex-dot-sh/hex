#include <sstream>
#include <string>

extern "C" const char *words(int count) {
  static std::string text;
  std::ostringstream out;
  out << "C++ counts to " << count;
  text = out.str();
  return text.c_str();
}
